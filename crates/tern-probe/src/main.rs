use std::process::ExitCode;

use clap::Parser;
use tern_probe::{RadioReport, Report, Verdict, bluetooth_adapters, driver_for, evaluate};

/// Report which Tern link strategies this machine's Wi-Fi hardware can try.
/// Read-only; needs no privileges.
#[derive(Debug, Parser)]
#[command(version)]
struct Args {
    /// Emit machine-readable JSON (attach this to hardware reports).
    #[arg(long)]
    json: bool,
}

fn main() -> ExitCode {
    let args = Args::parse();
    let phys = match tern_nl80211::list_wiphys() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("tern-probe: cannot query nl80211: {e}");
            return ExitCode::FAILURE;
        }
    };
    let report = Report {
        kernel: std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .ok()
            .map(|s| s.trim().to_string()),
        bluetooth_adapters: bluetooth_adapters(),
        radios: phys
            .iter()
            .map(|w| RadioReport {
                phy: w.name.clone(),
                netdevs: w.netdevs.clone(),
                driver: driver_for(&w.name),
                strategies: evaluate(w),
            })
            .collect(),
    };

    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).expect("serialisable")
        );
        return ExitCode::SUCCESS;
    }

    println!("kernel     {}", report.kernel.as_deref().unwrap_or("?"));
    println!(
        "bluetooth  {}",
        if report.bluetooth_adapters.is_empty() {
            "none found (BLE discovery unavailable)".to_string()
        } else {
            report.bluetooth_adapters.join(", ")
        }
    );
    if report.radios.is_empty() {
        println!("\nNo Wi-Fi radios found.");
    }
    for r in &report.radios {
        println!(
            "\n{} [{}] driver={}",
            r.phy,
            r.netdevs.join(", "),
            r.driver.as_deref().unwrap_or("?")
        );
        for s in &r.strategies {
            let tag = match s.verdict {
                Verdict::Likely => "LIKELY      ",
                Verdict::Experimental => "EXPERIMENTAL",
                Verdict::Unavailable => "UNAVAILABLE ",
            };
            println!("  {tag} {:<13} {} ({})", s.id, s.summary, s.hypothesis);
            for c in &s.checks {
                let mark = match (c.ok, c.hard) {
                    (true, _) => "ok ",
                    (false, true) => "NO ",
                    (false, false) => "-- ",
                };
                println!("               {mark} {}", c.what);
            }
        }
    }
    ExitCode::SUCCESS
}
