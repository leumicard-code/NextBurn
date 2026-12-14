// ============================================================================
// main.rs — NextBurn V2 (GTK 4 + libadwaita GUI & CLI UEFI USB Burner)
// ============================================================================

use anyhow::Result;
use clap::{Parser, Subcommand};
use nextburn::{engine, gui};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

#[derive(Parser)]
#[command(
    name = "nextburn",
    version,
    about = "Modern GTK 4 + libadwaita Linux & Windows 10/11 UEFI USB Creator (GUI & CLI)"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Launch the NextBurn GTK 4 / libadwaita GUI
    Gui,
    /// Scan and list removable safe USB / SD drives
    List,
    /// Compute or verify SHA-256 checksum of an ISO image
    Verify {
        /// Path to the ISO image file
        #[arg(short, long)]
        iso: PathBuf,

        /// Optional expected SHA-256 hex digest to compare against
        #[arg(short, long)]
        expected: Option<String>,
    },
    /// Burn an ISO image to target USB device
    Burn {
        /// Path to the ISO image file
        #[arg(short, long)]
        iso: PathBuf,

        /// Target USB block device (e.g. /dev/sdb)
        #[arg(short, long)]
        device: PathBuf,

        /// Force Windows UEFI mode (auto-detected if omitted)
        #[arg(short, long)]
        windows: bool,

        /// Force Linux Raw Hybrid mode even if Windows hints exist
        #[arg(long)]
        raw: bool,

        /// Volume Label for the drive
        #[arg(short, long, default_value = "NEXTBURN")]
        label: String,

        /// Bypass Windows 11 TPM 2.0, SecureBoot & RAM checks (autounattend.xml)
        #[arg(long)]
        win11_bypass: bool,

        /// Hardware sync interval in MB (default: 32)
        #[arg(long, default_value_t = 32)]
        sync_mb: u64,

        /// Emit machine-readable NEXTBURN_JSON progress lines (used by pkexec GUI helper)
        #[arg(long)]
        json_progress: bool,
    },
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() == 1 {
        gui::run_gui();
        return Ok(());
    }

    let cli = Cli::parse();
    match cli.command {
        None | Some(Commands::Gui) => {
            gui::run_gui();
        }
        Some(Commands::List) => {
            let drives = engine::list_usb_drives()?;
            println!(
                "{:<14} {:<10} {:<15} {:<22}",
                "DEVICE", "SIZE", "VENDOR", "MODEL"
            );
            println!("{}", "-".repeat(65));
            if drives.is_empty() {
                println!("No removable USB drives detected.");
            } else {
                for d in drives {
                    println!(
                        "{:<14} {:<10} {:<15} {:<22}",
                        d.device.display(),
                        format!("{:.1} GB", d.size_gb),
                        d.vendor.trim(),
                        d.model.trim()
                    );
                }
            }
        }
        Some(Commands::Verify { iso, expected }) => {
            let cancel = AtomicBool::new(false);
            println!("Computing SHA-256 for {}...", iso.display());
            let hash = engine::compute_file_sha256(&iso, &cancel, |frac| {
                print!("\r  Progress: {:>3.0}%", frac * 100.0);
                let _ = std::io::stdout().flush();
            })?;
            println!("\nSHA-256: {}", hash);
            if let Some(exp) = expected {
                let norm = exp.trim().to_ascii_lowercase();
                if norm == hash {
                    println!("✅ Match! ISO checksum verified.");
                } else {
                    eprintln!("❌ Mismatch!\n  Expected: {}\n  Actual:   {}", norm, hash);
                    std::process::exit(2);
                }
            }
        }
        Some(Commands::Burn {
            iso,
            device,
            windows,
            raw,
            label,
            win11_bypass,
            sync_mb,
            json_progress,
        }) => {
            engine::ensure_root()?;
            engine::verify_safe_usb(&device)?;

            let iso_info = engine::inspect_iso(&iso)?;
            let is_win = if raw {
                false
            } else if windows {
                true
            } else {
                iso_info.is_windows
            };

            if let Ok(drives) = engine::list_usb_drives() {
                if let Some(d) = drives.iter().find(|d| d.device == device) {
                    engine::validate_iso_fits_drive(iso_info.size_bytes, d.size_bytes, is_win)?;
                }
            }

            let sync_bytes = sync_mb.clamp(4, 256) * 1024 * 1024;
            let cancel = Arc::new(AtomicBool::new(false));
            let (tx, rx): (
                std::sync::mpsc::Sender<engine::BurnProgress>,
                std::sync::mpsc::Receiver<engine::BurnProgress>,
            ) = std::sync::mpsc::channel();

            let handle = std::thread::spawn(move || {
                let mut last_phase = String::new();
                while let Ok(prog) = rx.recv() {
                    if json_progress {
                        if let Ok(line) = serde_json::to_string(&prog) {
                            println!("NEXTBURN_JSON:{}", line);
                            let _ = std::io::stdout().flush();
                        }
                        if prog.is_done {
                            break;
                        }
                        continue;
                    }

                    if prog.phase != last_phase {
                        println!("\n📌 {}", prog.phase);
                        last_phase = prog.phase.clone();
                    }
                    if prog.total_bytes > 0 {
                        print!(
                            "\r[{:>3.0}%] Transferred: {:.2} GB / {:.2} GB  •  Speed: {:.1} MB/s  •  ETA: {}s",
                            prog.fraction * 100.0,
                            prog.bytes_written as f64 / 1_000_000_000.0,
                            prog.total_bytes as f64 / 1_000_000_000.0,
                            prog.speed_mb_s,
                            prog.eta_secs
                        );
                        std::io::stdout().flush().ok();
                    }
                    if prog.is_done {
                        if let Some(err) = prog.error {
                            eprintln!("\n❌ Error: {}", err);
                        } else {
                            println!("\n✅ Done!");
                        }
                        break;
                    }
                }
            });

            let res = if is_win {
                if !json_progress {
                    println!("🪟 Mode: Windows 10/11 UEFI Dual-Partition (FAT32 Boot + NTFS Data)");
                }
                engine::burn_windows_iso(
                    &iso,
                    &device,
                    &label,
                    win11_bypass,
                    sync_bytes,
                    &cancel,
                    tx.clone(),
                )
            } else {
                if !json_progress {
                    println!("🐧 Mode: Linux Hybrid Image (O_SYNC Direct Write)");
                }
                engine::burn_raw_iso(&iso, &device, sync_bytes, &cancel, tx.clone())
            };

            if let Err(ref e) = res {
                let _ = tx.send(engine::BurnProgress::failed("Burn Failed", &e.to_string()));
            }
            drop(tx);
            handle.join().ok();
            res?;
        }
    }
    Ok(())
}
