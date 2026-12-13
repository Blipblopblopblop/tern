//! `ternd`: runs the AirDrop receiver and the `_airdrop._tcp` responder on
//! one network interface, and asks on the terminal before accepting files.
//!
//! It does not provide an AWDL link, so Apple devices cannot reach it yet.

mod iface;
mod text;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use clap::Parser;
use tern_airdrop::mdns::{self, AirDropService};
use tern_airdrop::messages::AskRequest;
use tern_airdrop::server::{Config, Event, Receiver, self_signed_tls};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

/// AirDrop receiver service (research preview).
#[derive(Debug, Parser)]
#[command(version)]
struct Args {
    /// Network interface to serve on. Needs an IPv6 link-local address.
    #[arg(long)]
    interface: String,
    /// Existing directory where accepted files are saved.
    #[arg(long)]
    dir: PathBuf,
    /// Name shown to senders.
    #[arg(long, default_value = "Linux")]
    name: String,
}

/// One line describing what a sender wants to send. Everything in it comes
/// from the network, so it is cleaned before it reaches the terminal.
fn describe(req: &AskRequest) -> String {
    const SHOWN: usize = 5;
    let mut names: Vec<String> = req
        .files
        .iter()
        .take(SHOWN)
        .map(|f| text::clean(&f.file_name))
        .collect();
    if req.files.len() > SHOWN {
        names.push(format!("and {} more", req.files.len() - SHOWN));
    }
    if let Some(items) = &req.items {
        names.extend(items.iter().take(SHOWN).map(|i| text::clean(i)));
    }
    format!(
        "{} wants to send: {}",
        text::clean(&req.sender_computer_name),
        names.join(", ")
    )
}

/// Reads terminal lines on a dedicated thread, so an unanswered question
/// never leaves a second reader behind.
fn stdin_lines() -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel(8);
    std::thread::spawn(move || {
        for line in std::io::stdin().lines() {
            let Ok(line) = line else { break };
            if tx.blocking_send(line).is_err() {
                break;
            }
        }
    });
    rx
}

async fn run(args: Args) -> Result<(), Box<dyn std::error::Error>> {
    let link = iface::lookup(&args.interface)?;
    let svc = AirDropService::random(link.addr)?;
    let cfg = Config::new(&args.name, args.dir);
    let ask_timeout = cfg.ask_timeout;

    let (tx, mut events) = mpsc::channel(8);
    let receiver = Receiver::new(cfg, self_signed_tls(&svc.host_name())?, tx)?;
    let addr = std::net::SocketAddrV6::new(link.addr, svc.port, 0, link.index);
    let listener = TcpListener::bind(addr).await?;

    let sock = mdns::net::open(link.index)?;
    let stop = Arc::new(AtomicBool::new(false));
    let responder = {
        let (stop, svc, index) = (stop.clone(), svc.clone(), link.index);
        std::thread::spawn(move || {
            mdns::net::serve(&sock, index, &svc, || stop.load(Ordering::Relaxed))
        })
    };
    let server = tokio::spawn(receiver.serve(listener));
    println!(
        "serving on {} ([{}]:{})",
        args.interface, link.addr, svc.port
    );

    let mut lines = stdin_lines();
    loop {
        let event = tokio::select! {
            _ = tokio::signal::ctrl_c() => break,
            e = events.recv() => e,
        };
        match event {
            Some(Event::Ask {
                request, decide, ..
            }) => {
                while lines.try_recv().is_ok() {} // drop anything typed earlier
                println!("{}\nAccept? [y/N]", describe(&request));
                let answer = tokio::time::timeout(ask_timeout, lines.recv()).await;
                let yes = matches!(answer, Ok(Some(a)) if a.trim().eq_ignore_ascii_case("y"));
                let _ = decide.send(yes);
                println!("{}", if yes { "accepted" } else { "declined" });
            }
            Some(Event::Received { saved, .. }) => {
                for p in saved {
                    println!("saved {}", text::clean(&p.display().to_string()));
                }
            }
            Some(Event::Failed { reason, .. }) => {
                println!("transfer failed: {}", text::clean(&reason));
            }
            None => break,
        }
    }

    stop.store(true, Ordering::Relaxed);
    server.abort();
    responder.join().map_err(|_| "mDNS thread panicked")??;
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    match run(Args::parse()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ternd: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tern_airdrop::messages::AskFile;

    #[test]
    fn description_is_cleaned_and_bounded() {
        let req = AskRequest {
            sender_computer_name: "Evil\x1b[2J\nPhone".into(),
            files: (0..8)
                .map(|i| AskFile {
                    file_name: format!("f{i}"),
                    ..AskFile::default()
                })
                .collect(),
            ..AskRequest::default()
        };
        let d = describe(&req);
        assert!(!d.contains('\x1b') && !d.contains('\n'));
        assert!(d.ends_with("f4, and 3 more"), "{d}");
    }
}
