# NextBurn V2.0 — Modern UEFI USB Creator
<img width="510" height="988" alt="6yyy" src="https://github.com/user-attachments/assets/c35c1ff4-f364-475a-8616-f57eec97411d" />


**Modern Rust + GTK 4 + libadwaita UEFI USB Creator**
**Built for blazing speed, safety & zero bloat**

NextBurn is a production-grade USB creator for Linux. Same proven workflow as the classic USB burners — pick a USB, pick an ISO, press START — but rebuilt from scratch in pure Rust with a modern, elegant GTK 4 interface.

No bloat. No layers. No toaster behavior. Just a perfect engine + a perfect UI.

[NextBurn](screenshots/nextburn-main.png)

---

## Why NextBurn?

Most USB creators are either powerful but ugly and old, or beautiful but unsafe.

NextBurn is both:

- **Perfect engine** — Pure Rust, direct `O_SYNC` streaming, controlled sync, accurate progress with speed + ETA.
- **Perfect UI** — GTK 4 + libadwaita, rounded cards, breathing space, warm elegant colors, symmetric layout.
- **Perfect safety** — It cannot delete your system disk by accident. Ever.

> Same software, new suit. Same engine, flagship look.

---

## Features

### Windows 10 / 11 UEFI Dual-Partition
- **FAT32 Boot + NTFS Data** — Correct UEFI layout, not a hack.
- GPT partition table: 1536M `UEFI_BOOT` + rest `WIN_INSTALL`.
- Copies full Windows image to NTFS, and only the UEFI boot subset (`boot.wim` + boot files) to FAT32 — because FAT32 cannot hold a 6 GB `install.wim`.
- `autounattend.xml` injection.

### Optional Windows 11 Bypass
One toggle enables:
- Bypass TPM 2.0 Check
- Bypass SecureBoot Check
- Bypass RAM Check
- Bypass CPU Check
- Bypass Storage Check

Via `reg add HKLM\SYSTEM\Setup\LabConfig` in `windowsPE` phase. Automatic, no manual editing.

### Linux / BSD Hybrid ISO
- Direct raw `O_SYNC` streaming.
- 4 MB I/O buffer.
- `sync_data()` every 32 MB.
- Live progress: speed MB/s, GB written / total, ETA.

### Safety First — Hardware Safety Lock
NextBurn will **refuse** to burn if the target is not safe:

- Target must be listed in `/sys/block/<dev>/removable` as `1`
- Target must not hold critical mounts: `/`, `/boot`, `/boot/efi`, `/home`, `/var`
- Target is re-verified with `verify_safe_usb()` right before every burn
- All partitions are unmounted with `umount -l` before writing

This shields `/dev/sda` and all internal system disks.

### ISO Inspection
NextBurn detects the ISO type automatically:

1. **7z probe** — checks for `sources/install.wim` / `install.esd` / `boot.wim` without mounting
2. **Mount probe** — mounts ISO read-only (if root) and checks for Windows files
3. **Filename heuristic** — `windows`, `win10`, `win11` fallback

Result:
- `🪟 Windows 10/11 UEFI Dual-Partition (FAT32 Boot + NTFS Data)`
- `🐧 Linux / BSD Hybrid Image (Raw Stream O_SYNC)`

### Integrity
- **SHA-256 Verifier** for ISO images
- **Polkit (pkexec)** safe elevation — no running the whole UI as root

### Themes
Not just one color. NextBurn ships with a full theme system:

- Dark Elegance, Light, Nord, Sepia, and more
- Per-element color choice — Toolbar, Text & Icons, Background, Accent
- Same engine, different suit. Pick what you like.

---

## How It Works

### 1. Target USB / SD Device
Pick your removable drive. NextBurn shows:
```
/dev/sdb (61.5 GB) — USB SanDisk 3.2Gen1 • Verified Removable
```
Internal disks are hidden and shielded.

### 2. Boot Selection (ISO / IMG)
Pick a file or drag & drop any `.iso` image onto the window.
NextBurn auto-detects Windows vs Linux.

### 3. Format & Target Options
- Volume Label (e.g. `NEXTBURN`)
- Target Write Mode: `Auto-Detect` — dual-partition UEFI for Windows, `O_SYNC` raw stream for Linux
- Bypass Windows 11 Requirements toggle

### 4. Progress & Telemetry
Live:
- Progress bar
- Speed: `0.0 MB/s`
- Transferred: `0.00 / 0.00 GB`
- ETA: `--:--:--`

Then press:

### 🔥 START

---

## Tech Stack

- **Language:** Pure Rust
- **UI:** GTK 4 + libadwaita
- **Engine:** `engine.rs` — USB Discovery, ISO Inspection, Burners
- **Mounting:** RAII `MountGuard` — auto `mount` / `sync` / `umount` / cleanup on drop
- **Partitioning:** `sfdisk`, `wipefs`, `blockdev --rereadpt`, `partprobe`, `udevadm settle`
- **Filesystems:** `mkfs.vfat -F 32`, `mkfs.ntfs -Q -F`
- **Copy Engine:** 4 MB buffer, `sync_data()` every 32 MB, 150 ms progress updates

No C++. No Qt. No Electron. No bloat.

---

## Build From Source

### Requirements

- Rust (stable)
- GTK 4 + libadwaita development packages
- `7z`, `sfdisk`, `wipefs`, `mkfs.vfat`, `mkfs.ntfs`, `partprobe`, `udevadm`
- `pkexec` for Polkit elevation

On OpenMandriva / Fedora:
```bash
sudo dnf install gtk4-devel libadwaita-devel rust cargo
sudo dnf install p7zip sfdisk dosfstools ntfs-3g util-linux
```

On Debian / Ubuntu:
```bash
sudo apt install libgtk-4-dev libadwaita-1-dev cargo
sudo apt install p7zip-full util-linux dosfstools ntfs-3g
```

### Build

```bash
git clone https://github.com/<your-username>/nextburn.git
cd nextburn
cargo build --release
```

Run:
```bash
./target/release/nextburn
```

For burning, NextBurn will request elevation via Polkit automatically.

---

## Project Structure

```
nextburn/
├── src/
│   ├── main.rs          # GTK 4 + libadwaita UI
│   ├── engine.rs        # Core Engine: USB Discovery, ISO Inspection & Burners
│   ├── themes.rs        # Theme system
│   └── config.rs        # Config
├── Cargo.toml
├── README.md
└── screenshots/
```

### Engine API (`engine.rs`)

```rust
list_usb_drives() -> Result<Vec<UsbDrive>>
verify_safe_usb(dev: &Path) -> Result<()>
inspect_iso(iso_path: &Path) -> Result<IsoInfo>
burn_raw_iso(iso_path, dev_path, tx: Sender<BurnProgress>) -> Result<()>
burn_windows_iso(iso_path, dev_path, label, win11_bypass, tx) -> Result<()>
```

Progress is streamed via `mpsc::Sender<BurnProgress>` with `phase`, `fraction`, `bytes_written`, `total_bytes`, `speed_mb_s`, `eta_secs`.

---

## Screenshots

| Main Window | About |
|---|---|
| [Main](screenshots/nextburn-main.png) | [About](screenshots/nextburn-about.png) |

---

## Developer

**Shay Kadosh — Studio Desktop Suite**

Built with the philosophy:
> Understand every line. Build precise, not bloated. Studio-level engine underneath, simple like a phone on top.

---

## License

See `LICENSE` file.

---

## Disclaimer

Burning an ISO erases the target USB drive. NextBurn includes multiple hardware safety locks, but always double-check you selected the correct removable drive before pressing START.
