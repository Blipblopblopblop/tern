//! The AirDrop receiver: an HTTPS server answering `/Discover`, `/Ask` and
//! `/Upload` (TN-RES-001 L4, L5).
//!
//! - TLS with a fresh self-signed certificate per run (Everyone mode needs
//!   no Apple-issued identity; Q2 checks that iOS 27 still accepts this).
//! - Nothing is saved unless the user (through [`Event::Ask`]) accepted a
//!   matching `/Ask` from the same peer address shortly before.
//! - Uploads stream through [`crate::archive`] into a private staging
//!   directory, then move into the download directory under unique names.
//! - Bodies, connections and handshakes are bounded (TN-SEC-001).

use std::collections::HashMap;
use std::convert::Infallible;
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::Bytes;
use futures_util::TryStreamExt;
use http_body_util::{BodyDataStream, BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, mpsc, oneshot};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls;

use crate::archive::{self, Limits};
use crate::messages::{
    AskRequest, AskResponse, DiscoverRequest, DiscoverResponse, MAX_PLIST_BYTES, from_plist,
    to_plist,
};

/// Receiver settings.
#[derive(Debug, Clone)]
pub struct Config {
    /// Shown on the sender's share sheet.
    pub computer_name: String,
    pub model_name: String,
    /// Where accepted files end up. Must exist.
    pub download_dir: PathBuf,
    pub limits: Limits,
    /// How long the user has to accept an `/Ask`.
    pub ask_timeout: Duration,
    /// How long an accepted `/Ask` stays valid for its `/Upload`.
    pub upload_window: Duration,
    pub max_connections: usize,
    pub handshake_timeout: Duration,
}

impl Config {
    pub fn new(computer_name: &str, download_dir: PathBuf) -> Self {
        Self {
            computer_name: computer_name.to_string(),
            model_name: "Tern".to_string(),
            download_dir,
            limits: Limits::default(),
            ask_timeout: Duration::from_secs(60),
            upload_window: Duration::from_secs(120),
            max_connections: 16,
            handshake_timeout: Duration::from_secs(10),
        }
    }
}

/// What the receiver reports to its owner (daemon, UI, tests).
#[derive(Debug)]
pub enum Event {
    /// A sender asks to send files. Reply `true` to accept. Dropping the
    /// sender or not replying within `ask_timeout` declines.
    Ask {
        peer: SocketAddr,
        request: Box<AskRequest>,
        decide: oneshot::Sender<bool>,
    },
    /// Files were saved (paths are inside `download_dir`).
    Received {
        peer: SocketAddr,
        sender_name: String,
        saved: Vec<PathBuf>,
    },
    /// An accepted transfer failed; nothing from it was kept.
    Failed { peer: SocketAddr, reason: String },
}

#[derive(Debug)]
struct Accepted {
    sender_name: String,
    expires: Instant,
}

struct State {
    cfg: Config,
    events: mpsc::Sender<Event>,
    accepted: Mutex<HashMap<IpAddr, Accepted>>,
}

/// The HTTPS AirDrop receiver.
pub struct Receiver {
    state: Arc<State>,
    tls: TlsAcceptor,
}

impl std::fmt::Debug for Receiver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Receiver")
            .field("computer_name", &self.state.cfg.computer_name)
            .finish_non_exhaustive()
    }
}

/// Builds a TLS acceptor with a fresh self-signed certificate.
pub fn self_signed_tls(host: &str) -> Result<TlsAcceptor, Box<dyn std::error::Error>> {
    let ck = rcgen::generate_simple_self_signed(vec![host.to_string()])?;
    let cert = ck.cert.der().clone();
    let key = rustls::pki_types::PrivateKeyDer::Pkcs8(ck.key_pair.serialize_der().into());
    // rustls 0.23.48 deprecated the *ring* provider for lacking post-quantum
    // key exchange. We keep it for now (pure Rust build, iOS negotiates
    // X25519 either way); moving to aws-lc-rs is tracked in TN-SEC-001.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)?;
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(TlsAcceptor::from(Arc::new(cfg)))
}

impl Receiver {
    pub fn new(cfg: Config, tls: TlsAcceptor, events: mpsc::Sender<Event>) -> io::Result<Self> {
        if !cfg.download_dir.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "download directory {} does not exist",
                    cfg.download_dir.display()
                ),
            ));
        }
        Ok(Self {
            state: Arc::new(State {
                cfg,
                events,
                accepted: Mutex::new(HashMap::new()),
            }),
            tls,
        })
    }

    /// Accepts connections until the listener fails.
    pub async fn serve(self, listener: TcpListener) -> io::Result<()> {
        let slots = Arc::new(Semaphore::new(self.state.cfg.max_connections));
        loop {
            let (tcp, peer) = listener.accept().await?;
            let Ok(permit) = slots.clone().try_acquire_owned() else {
                continue; // over the connection limit: drop it
            };
            let tls = self.tls.clone();
            let state = self.state.clone();
            tokio::spawn(async move {
                let _permit = permit;
                let hs = tokio::time::timeout(state.cfg.handshake_timeout, tls.accept(tcp));
                let Ok(Ok(stream)) = hs.await else {
                    return;
                };
                let svc = service_fn(move |req| handle(state.clone(), peer, req));
                let _ = hyper::server::conn::http1::Builder::new()
                    .keep_alive(true)
                    .serve_connection(TokioIo::new(stream), svc)
                    .await;
            });
        }
    }
}

type Resp = Response<Full<Bytes>>;

fn status(code: StatusCode) -> Resp {
    let mut r = Response::new(Full::new(Bytes::new()));
    *r.status_mut() = code;
    r
}

fn plist_response(body: Vec<u8>) -> Resp {
    let mut r = Response::new(Full::new(Bytes::from(body)));
    r.headers_mut().insert(
        hyper::header::CONTENT_TYPE,
        hyper::header::HeaderValue::from_static("application/octet-stream"),
    );
    r
}

async fn read_plist_body(req: Request<Incoming>) -> Option<Bytes> {
    Limited::new(req.into_body(), MAX_PLIST_BYTES)
        .collect()
        .await
        .ok()
        .map(|c| c.to_bytes())
}

async fn handle(
    state: Arc<State>,
    peer: SocketAddr,
    req: Request<Incoming>,
) -> Result<Resp, Infallible> {
    if req.method() != Method::POST {
        return Ok(status(StatusCode::METHOD_NOT_ALLOWED));
    }
    let resp = match req.uri().path() {
        "/Discover" => discover(&state, req).await,
        "/Ask" => ask(&state, peer, req).await,
        "/Upload" => upload(&state, peer, req).await,
        _ => status(StatusCode::NOT_FOUND),
    };
    Ok(resp)
}

async fn discover(state: &State, req: Request<Incoming>) -> Resp {
    let Some(body) = read_plist_body(req).await else {
        return status(StatusCode::PAYLOAD_TOO_LARGE);
    };
    // An empty body is fine; a non-empty one must at least parse.
    if !body.is_empty() && from_plist::<DiscoverRequest>(&body).is_err() {
        return status(StatusCode::BAD_REQUEST);
    }
    let r = DiscoverResponse::new(&state.cfg.computer_name, &state.cfg.model_name);
    plist_response(to_plist(&r))
}

async fn ask(state: &State, peer: SocketAddr, req: Request<Incoming>) -> Resp {
    let Some(body) = read_plist_body(req).await else {
        return status(StatusCode::PAYLOAD_TOO_LARGE);
    };
    let Ok(request) = from_plist::<AskRequest>(&body) else {
        return status(StatusCode::BAD_REQUEST);
    };
    let sender_name = request.sender_computer_name.clone();
    let (tx, rx) = oneshot::channel();
    let ev = Event::Ask {
        peer,
        request: Box::new(request),
        decide: tx,
    };
    if state.events.send(ev).await.is_err() {
        return status(StatusCode::FORBIDDEN);
    }
    let accepted = matches!(
        tokio::time::timeout(state.cfg.ask_timeout, rx).await,
        Ok(Ok(true))
    );
    if !accepted {
        return status(StatusCode::FORBIDDEN);
    }
    state.accepted.lock().unwrap().insert(
        peer.ip(),
        Accepted {
            sender_name,
            expires: Instant::now() + state.cfg.upload_window,
        },
    );
    plist_response(to_plist(&AskResponse {
        receiver_computer_name: state.cfg.computer_name.clone(),
        receiver_model_name: state.cfg.model_name.clone(),
    }))
}

async fn upload(state: &State, peer: SocketAddr, req: Request<Incoming>) -> Resp {
    // One upload per accepted /Ask, from the same address, within the window.
    let grant = state.accepted.lock().unwrap().remove(&peer.ip());
    let Some(grant) = grant.filter(|g| g.expires > Instant::now()) else {
        return status(StatusCode::FORBIDDEN);
    };

    let staging = match make_staging(&state.cfg.download_dir) {
        Ok(p) => p,
        Err(_) => return status(StatusCode::INTERNAL_SERVER_ERROR),
    };
    let stream = BodyDataStream::new(req.into_body()).map_err(io::Error::other);
    let reader = tokio_util::io::SyncIoBridge::new(tokio_util::io::StreamReader::new(stream));
    let limits = state.cfg.limits;
    let dest = staging.clone();
    let result =
        tokio::task::spawn_blocking(move || archive::extract_gzip_cpio(reader, &dest, &limits))
            .await;

    let outcome = match result {
        Ok(Ok(_)) => publish(&staging, &state.cfg.download_dir).map_err(|e| e.to_string()),
        Ok(Err(e)) => Err(e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    let _ = std::fs::remove_dir_all(&staging);
    match outcome {
        Ok(saved) => {
            let _ = state
                .events
                .send(Event::Received {
                    peer,
                    sender_name: grant.sender_name,
                    saved,
                })
                .await;
            status(StatusCode::OK)
        }
        Err(reason) => {
            let _ = state.events.send(Event::Failed { peer, reason }).await;
            status(StatusCode::BAD_REQUEST)
        }
    }
}

fn make_staging(download_dir: &Path) -> io::Result<PathBuf> {
    let mut r = [0u8; 8];
    getrandom::fill(&mut r).map_err(|e| io::Error::other(e.to_string()))?;
    let name: String = r.iter().map(|b| format!("{b:02x}")).collect();
    let p = download_dir.join(format!(".tern-incoming-{name}"));
    std::fs::DirBuilder::new().mode(0o700).create(&p)?;
    Ok(p)
}

/// Picks `name`, or `name (2)`, `name (3)`, … so nothing is overwritten.
fn unique_path(dir: &Path, name: &std::ffi::OsStr) -> io::Result<PathBuf> {
    let first = dir.join(name);
    if std::fs::symlink_metadata(&first).is_err() {
        return Ok(first);
    }
    let p = Path::new(name);
    let stem = p.file_stem().unwrap_or(name).to_string_lossy();
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for n in 2..10_000 {
        let c = dir.join(format!("{stem} ({n}){ext}"));
        if std::fs::symlink_metadata(&c).is_err() {
            return Ok(c);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free file name",
    ))
}

/// Moves each top-level item from staging into the download directory.
fn publish(staging: &Path, download_dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut saved = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(staging)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let to = unique_path(download_dir, &e.file_name())?;
        std::fs::rename(e.path(), &to)?;
        saved.push(to);
    }
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_names_never_overwrite() {
        let d = tempfile::tempdir().unwrap();
        let n = std::ffi::OsStr::new("IMG_1.HEIC");
        assert_eq!(
            unique_path(d.path(), n).unwrap(),
            d.path().join("IMG_1.HEIC")
        );
        std::fs::write(d.path().join("IMG_1.HEIC"), b"x").unwrap();
        assert_eq!(
            unique_path(d.path(), n).unwrap(),
            d.path().join("IMG_1 (2).HEIC")
        );
        std::fs::write(d.path().join("IMG_1 (2).HEIC"), b"x").unwrap();
        assert_eq!(
            unique_path(d.path(), n).unwrap(),
            d.path().join("IMG_1 (3).HEIC")
        );
        let n = std::ffi::OsStr::new("Folder");
        std::fs::create_dir(d.path().join("Folder")).unwrap();
        assert_eq!(
            unique_path(d.path(), n).unwrap(),
            d.path().join("Folder (2)")
        );
    }
}
