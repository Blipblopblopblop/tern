//! End to end: a simulated iPhone sender talks to the receiver over real TLS
//! on loopback: /Discover, /Ask, /Upload, plus the refusal paths.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::{Request, StatusCode};
use hyper_util::rt::TokioIo;
use tern_airdrop::archive::build;
use tern_airdrop::messages::{AskFile, AskRequest, DiscoverResponse, from_plist, to_plist};
use tern_airdrop::server::{Config, Event, Receiver, self_signed_tls};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls::{self, pki_types};

/// Accepts any server certificate, as an AirDrop sender in Everyone mode
/// does with the receiver's self-signed one. Test-only.
#[derive(Debug)]
struct AnyCert(Arc<rustls::crypto::CryptoProvider>);

impl rustls::client::danger::ServerCertVerifier for AnyCert {
    fn verify_server_cert(
        &self,
        _: &pki_types::CertificateDer<'_>,
        _: &[pki_types::CertificateDer<'_>],
        _: &pki_types::ServerName<'_>,
        _: &[u8],
        _: pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &pki_types::CertificateDer<'_>,
        d: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(m, c, d, &self.0.signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &pki_types::CertificateDer<'_>,
        d: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(m, c, d, &self.0.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

struct Sender {
    tx: hyper::client::conn::http1::SendRequest<Full<Bytes>>,
}

impl Sender {
    async fn connect(addr: SocketAddr) -> Self {
        #[allow(deprecated)] // see server.rs
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let cfg = rustls::ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AnyCert(provider)))
            .with_no_client_auth();
        let tcp = TcpStream::connect(addr).await.unwrap();
        let name = pki_types::ServerName::try_from("receiver.local").unwrap();
        let tls = TlsConnector::from(Arc::new(cfg))
            .connect(name, tcp)
            .await
            .unwrap();
        let (tx, conn) = hyper::client::conn::http1::handshake(TokioIo::new(tls))
            .await
            .unwrap();
        tokio::spawn(conn);
        Self { tx }
    }

    async fn post(&mut self, path: &str, ctype: &str, body: Vec<u8>) -> (StatusCode, Bytes) {
        let req = Request::post(path)
            .header("host", "receiver.local")
            .header("content-type", ctype)
            .body(Full::new(Bytes::from(body)))
            .unwrap();
        let resp = self.tx.send_request(req).await.unwrap();
        let st = resp.status();
        (st, resp.into_body().collect().await.unwrap().to_bytes())
    }

    async fn ask(&mut self, files: &[&str]) -> StatusCode {
        let req = AskRequest {
            sender_computer_name: "Test iPhone".into(),
            sender_id: "0123456789ab".into(),
            files: files
                .iter()
                .map(|f| AskFile {
                    file_name: f.trim_start_matches("./").into(),
                    file_type: "public.heic".into(),
                    file_bom_path: (*f).into(),
                    ..AskFile::default()
                })
                .collect(),
            ..AskRequest::default()
        };
        self.post("/Ask", "application/octet-stream", to_plist(&req))
            .await
            .0
    }

    async fn upload(&mut self, archive: Vec<u8>) -> StatusCode {
        self.post("/Upload", "application/x-cpio", build::gzip(&archive))
            .await
            .0
    }
}

struct Harness {
    addr: SocketAddr,
    dir: tempfile::TempDir,
    events: mpsc::Receiver<Event>,
}

/// Starts a receiver whose user answers every /Ask with `accept`.
async fn start(accept: bool) -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let mut cfg = Config::new("Linux Laptop", dir.path().to_path_buf());
    cfg.ask_timeout = Duration::from_secs(5);
    let (ev_tx, mut ev_rx) = mpsc::channel(16);
    let (out_tx, out_rx) = mpsc::channel(16);
    let rx = Receiver::new(cfg, self_signed_tls("receiver.local").unwrap(), ev_tx).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(rx.serve(listener));
    // The "user": decides asks, forwards everything for assertions.
    tokio::spawn(async move {
        while let Some(ev) = ev_rx.recv().await {
            let ev = match ev {
                Event::Ask {
                    peer,
                    request,
                    decide,
                } => {
                    let _ = decide.send(accept);
                    Event::Ask {
                        peer,
                        request,
                        decide: tokio::sync::oneshot::channel().0,
                    }
                }
                other => other,
            };
            if out_tx.send(ev).await.is_err() {
                break;
            }
        }
    });
    Harness {
        addr,
        dir,
        events: out_rx,
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[tokio::test]
async fn full_transfer_discover_ask_upload() {
    let mut h = start(true).await;
    let mut s = Sender::connect(h.addr).await;

    let (st, body) = s
        .post("/Discover", "application/octet-stream", vec![])
        .await;
    assert_eq!(st, StatusCode::OK);
    let d: DiscoverResponse = from_plist(&body).unwrap();
    assert_eq!(d.receiver_computer_name, "Linux Laptop");
    assert!(d.receiver_record_data.is_none());

    assert_eq!(s.ask(&["./IMG_0001.HEIC", "./Notes"]).await, StatusCode::OK);
    let archive = build::odc(&[
        ("./IMG_0001.HEIC", Some(b"photo")),
        ("./Notes", None),
        ("./Notes/a.txt", Some(b"note")),
    ]);
    assert_eq!(s.upload(archive).await, StatusCode::OK);

    assert!(matches!(h.events.recv().await, Some(Event::Ask { .. })));
    match h.events.recv().await {
        Some(Event::Received {
            sender_name, saved, ..
        }) => {
            assert_eq!(sender_name, "Test iPhone");
            assert_eq!(saved.len(), 2);
        }
        other => panic!("expected Received, got {other:?}"),
    }
    assert_eq!(
        names(h.dir.path()),
        ["IMG_0001.HEIC", "Notes"],
        "no staging left"
    );
    assert_eq!(
        std::fs::read(h.dir.path().join("Notes/a.txt")).unwrap(),
        b"note"
    );
}

#[tokio::test]
async fn upload_without_ask_is_refused() {
    let h = start(true).await;
    let mut s = Sender::connect(h.addr).await;
    let st = s.upload(build::odc(&[("./x", Some(b"x"))])).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    assert!(names(h.dir.path()).is_empty());
}

#[tokio::test]
async fn declined_ask_blocks_upload() {
    let h = start(false).await;
    let mut s = Sender::connect(h.addr).await;
    assert_eq!(s.ask(&["./x"]).await, StatusCode::FORBIDDEN);
    let st = s.upload(build::odc(&[("./x", Some(b"x"))])).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    assert!(names(h.dir.path()).is_empty());
}

#[tokio::test]
async fn one_ask_allows_one_upload() {
    let h = start(true).await;
    let mut s = Sender::connect(h.addr).await;
    assert_eq!(s.ask(&["./a"]).await, StatusCode::OK);
    assert_eq!(
        s.upload(build::odc(&[("./a", Some(b"1"))])).await,
        StatusCode::OK
    );
    let st = s.upload(build::odc(&[("./b", Some(b"2"))])).await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    assert_eq!(names(h.dir.path()), ["a"]);
}

#[tokio::test]
async fn malicious_archive_keeps_nothing() {
    let mut h = start(true).await;
    let mut s = Sender::connect(h.addr).await;
    assert_eq!(s.ask(&["./ok"]).await, StatusCode::OK);
    let archive = build::odc(&[("./ok", Some(b"fine")), ("../../escape", Some(b"bad"))]);
    assert_eq!(s.upload(archive).await, StatusCode::BAD_REQUEST);
    let _ask = h.events.recv().await;
    assert!(matches!(h.events.recv().await, Some(Event::Failed { .. })));
    assert!(names(h.dir.path()).is_empty(), "partial files removed too");
    assert!(!h.dir.path().parent().unwrap().join("escape").exists());
}

#[tokio::test]
async fn existing_files_are_not_overwritten() {
    let h = start(true).await;
    std::fs::write(h.dir.path().join("IMG.HEIC"), b"mine").unwrap();
    let mut s = Sender::connect(h.addr).await;
    assert_eq!(s.ask(&["./IMG.HEIC"]).await, StatusCode::OK);
    let st = s
        .upload(build::newc(&[("./IMG.HEIC", Some(b"theirs"))]))
        .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        std::fs::read(h.dir.path().join("IMG.HEIC")).unwrap(),
        b"mine"
    );
    assert_eq!(
        std::fs::read(h.dir.path().join("IMG (2).HEIC")).unwrap(),
        b"theirs"
    );
}

#[tokio::test]
async fn unknown_paths_and_methods() {
    let h = start(true).await;
    let mut s = Sender::connect(h.addr).await;
    assert_eq!(s.post("/Nope", "x", vec![]).await.0, StatusCode::NOT_FOUND);
    assert_eq!(
        s.post("/Ask", "application/octet-stream", b"junk".to_vec())
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
}
