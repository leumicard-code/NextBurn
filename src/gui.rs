// ============================================================================
// gui.rs — NextBurn V2 Modern GTK 4 + libadwaita UEFI USB Creator
// ============================================================================

use std::cell::RefCell;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use adw::prelude::*;
use gtk::gdk;
use gtk::gio;
use gtk::glib;

use crate::config::NextBurnConfig;
use crate::engine::{self, BurnProgress, IsoInfo, UsbDrive};
use crate::themes::{ALL_THEMES, StudioTheme};

const APP_ID: &str = "io.github.shaykadosh.NextBurn";

enum UiEvent {
    DrivesScanned(Vec<UsbDrive>),
    IsoInspected {
        path: PathBuf,
        result: Result<IsoInfo, String>,
    },
    BurnTick(BurnProgress),
    ShaProgress(f32),
    ShaDone(Result<String, String>),
}

struct ShaSession {
    lbl_hash: gtk::Label,
    lbl_match: gtk::Label,
    progress: gtk::ProgressBar,
    entry_expected: gtk::Entry,
    computed_hash: Rc<RefCell<Option<String>>>,
}

struct AppState {
    cfg: NextBurnConfig,
    css_provider: gtk::CssProvider,
    window: adw::ApplicationWindow,
    toast_overlay: adw::ToastOverlay,
    drive_combo: adw::ComboRow,
    drive_info_row: adw::ActionRow,
    iso_row: adw::ActionRow,
    iso_format_row: adw::ActionRow,
    btn_sha256: gtk::Button,
    label_entry: adw::EntryRow,
    mode_combo: adw::ComboRow,
    bypass_switch: adw::SwitchRow,
    progress_bar: gtk::ProgressBar,
    phase_label: gtk::Label,
    pill_speed: gtk::Label,
    pill_xfer: gtk::Label,
    pill_eta: gtk::Label,
    btn_burn: gtk::Button,
    btn_rescan: gtk::Button,
    btn_browse: gtk::Button,

    drives: Vec<UsbDrive>,
    selected_iso: Option<IsoInfo>,
    is_burning: bool,
    burn_cancel: Option<Arc<AtomicBool>>,
    pkexec_child: Option<Arc<Mutex<Option<Child>>>>,
    sha_session: Option<ShaSession>,
    ui_tx: async_channel::Sender<UiEvent>,
}

pub fn run_gui() {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(build_ui);
    app.run_with_args::<&str>(&[]);
}

fn build_ui(app: &adw::Application) {
    let cfg = NextBurnConfig::load();
    let theme = StudioTheme::by_index(cfg.theme_index);
    theme.apply_adwaita();

    let css_provider = gtk::CssProvider::new();
    css_provider.load_from_string(&theme.to_gtk_css());
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &css_provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("NextBurn — Modern UEFI USB Creator")
        .default_width(600)
        .default_height(760)
        .width_request(460)
        .build();
    window.add_css_class("nextburn-win");

    // ── HeaderBar + Hamburger Menu (3 lines) ───────────────────────────────
    let header = adw::HeaderBar::new();
    header.add_css_class("nextburn-header");
    let win_title = adw::WindowTitle::new("NextBurn", "Modern UEFI USB Creator");
    header.set_title_widget(Some(&win_title));

    let btn_rescan = gtk::Button::builder()
        .icon_name("view-refresh-symbolic")
        .tooltip_text("Rescan removable USB / SD drives")
        .build();
    header.pack_start(&btn_rescan);

    let badge_text = if engine::is_root() {
        "🛡️ Root"
    } else if engine::has_pkexec() || engine::is_flatpak() {
        "🔐 Polkit"
    } else {
        "⚠️ Non-Root"
    };
    let status_badge = gtk::Label::new(Some(badge_text));
    status_badge.add_css_class("status-badge");
    header.pack_start(&status_badge);

    // Three-line menu model
    let main_menu = gio::Menu::new();
    let themes_menu = gio::Menu::new();
    for (idx, t) in ALL_THEMES.iter().enumerate() {
        themes_menu.append(Some(t.name), Some(&format!("win.theme::{}", idx)));
    }
    main_menu.append_submenu(Some("Themes / ערכות צבעים"), &themes_menu);

    let sec_tools = gio::Menu::new();
    sec_tools.append(Some("Settings / הגדרות..."), Some("win.settings"));
    sec_tools.append(Some("Verify ISO SHA-256..."), Some("win.verify_sha256"));
    main_menu.append_section(None, &sec_tools);

    let sec_about = gio::Menu::new();
    sec_about.append(Some("About Developer / אודות המפתח"), Some("win.about"));
    main_menu.append_section(None, &sec_about);

    let menu_btn = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .menu_model(&main_menu)
        .tooltip_text("Menu (Settings, Themes, About)")
        .build();
    header.pack_end(&menu_btn);

    // ── Main Content Cards inside Clamp + ScrolledWindow ───────────────────
    let root_content = gtk::Box::new(gtk::Orientation::Vertical, 16);
    root_content.set_margin_top(16);
    root_content.set_margin_bottom(14);
    root_content.set_margin_start(16);
    root_content.set_margin_end(16);

    // Card 1: Target USB Device
    let grp_device = adw::PreferencesGroup::builder()
        .title("1. Target USB / SD Device")
        .description("Internal OS disks and critical mounts are strictly shielded.")
        .build();

    let drive_combo = adw::ComboRow::builder()
        .title("Removable Drive")
        .model(&gtk::StringList::new(&["Scanning drives..."]))
        .build();
    let drive_info_row = adw::ActionRow::builder()
        .title("Device Details")
        .subtitle("Scanning for removable USB / SD drives...")
        .build();
    grp_device.add(&drive_combo);
    grp_device.add(&drive_info_row);
    root_content.append(&grp_device);

    // Card 2: Boot Selection (ISO Image)
    let grp_iso = adw::PreferencesGroup::builder()
        .title("2. Boot Selection (ISO / IMG)")
        .description("Pick a file below or drag &amp; drop any .iso image onto this window.")
        .build();

    let btn_browse = gtk::Button::builder()
        .label("Browse...")
        .valign(gtk::Align::Center)
        .build();
    btn_browse.add_css_class("pill");

    let iso_row = adw::ActionRow::builder()
        .title("No ISO image selected")
        .subtitle("Supports Windows 10/11 UEFI &amp; Linux Hybrid ISOs")
        .build();
    iso_row.add_suffix(&btn_browse);
    iso_row.set_activatable_widget(Some(&btn_browse));

    let btn_sha256 = gtk::Button::builder()
        .label("SHA-256")
        .valign(gtk::Align::Center)
        .sensitive(false)
        .tooltip_text("Compute & verify ISO SHA-256 checksum")
        .build();

    let iso_format_row = adw::ActionRow::builder()
        .title("Detected Format")
        .subtitle("Waiting for ISO image")
        .build();
    iso_format_row.add_suffix(&btn_sha256);

    grp_iso.add(&iso_row);
    grp_iso.add(&iso_format_row);
    root_content.append(&grp_iso);

    // Card 3: Format & Target Options
    let grp_opts = adw::PreferencesGroup::builder()
        .title("3. Format &amp; Target Options")
        .build();

    let label_entry = adw::EntryRow::builder().title("Volume Label").build();
    label_entry.set_text(&cfg.default_label);

    let mode_combo = adw::ComboRow::builder()
        .title("Target Write Mode")
        .subtitle("Automatic picks dual-partition UEFI for Windows, O_SYNC raw stream for Linux")
        .model(&gtk::StringList::new(&[
            "Auto-Detect from ISO",
            "Windows 10/11 UEFI (FAT32 + NTFS)",
            "Linux Hybrid Raw Stream (O_SYNC)",
        ]))
        .build();

    let bypass_switch = adw::SwitchRow::builder()
        .title("Bypass Windows 11 Requirements")
        .subtitle("Injects autounattend.xml to bypass TPM 2.0, SecureBoot, 4GB RAM &amp; CPU checks")
        .active(cfg.win11_bypass_default)
        .build();

    grp_opts.add(&label_entry);
    grp_opts.add(&mode_combo);
    grp_opts.add(&bypass_switch);
    root_content.append(&grp_opts);

    // Card 4: Progress & Telemetry
    let grp_prog = adw::PreferencesGroup::builder()
        .title("4. Progress &amp; Telemetry")
        .build();

    let prog_card_row = adw::PreferencesRow::builder().activatable(false).build();
    let prog_inner = gtk::Box::new(gtk::Orientation::Vertical, 10);
    prog_inner.set_margin_top(12);
    prog_inner.set_margin_bottom(12);
    prog_inner.set_margin_start(14);
    prog_inner.set_margin_end(14);

    let progress_bar = gtk::ProgressBar::new();
    progress_bar.set_fraction(0.0);

    let phase_label = gtk::Label::new(Some("Ready to burn — select USB drive and ISO."));
    phase_label.set_halign(gtk::Align::Start);
    phase_label.set_wrap(true);
    phase_label.add_css_class("phase-title");

    let pills_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let pill_speed = make_telemetry_pill("Speed: 0.0 MB/s");
    let pill_xfer = make_telemetry_pill("0.00 / 0.00 GB");
    let pill_eta = make_telemetry_pill("ETA: --:--");
    pills_row.append(&pill_speed);
    pills_row.append(&pill_xfer);
    pills_row.append(&pill_eta);

    prog_inner.append(&progress_bar);
    prog_inner.append(&phase_label);
    prog_inner.append(&pills_row);
    prog_card_row.set_child(Some(&prog_inner));
    grp_prog.add(&prog_card_row);
    root_content.append(&grp_prog);

    let clamp = adw::Clamp::builder()
        .maximum_size(640)
        .tightening_threshold(480)
        .child(&root_content)
        .build();

    let scroll = gtk::ScrolledWindow::builder()
        .vexpand(true)
        .hexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&clamp)
        .build();

    // Bottom primary START / Cancel Action Bar
    let bottom_bar = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    bottom_bar.set_margin_top(8);
    bottom_bar.set_margin_bottom(14);
    bottom_bar.set_margin_start(16);
    bottom_bar.set_margin_end(16);
    bottom_bar.set_halign(gtk::Align::Center);

    let btn_burn = gtk::Button::builder()
        .label("🔥  START / צרוב כעת")
        .build();
    btn_burn.add_css_class("suggested-action");
    btn_burn.add_css_class("burn-primary-btn");
    bottom_bar.append(&btn_burn);

    let main_vbox = gtk::Box::new(gtk::Orientation::Vertical, 0);
    main_vbox.append(&scroll);
    main_vbox.append(&bottom_bar);

    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&main_vbox));

    let toolbar_view = adw::ToolbarView::new();
    toolbar_view.add_top_bar(&header);
    toolbar_view.set_content(Some(&toast_overlay));
    window.set_content(Some(&toolbar_view));

    let (ui_tx, ui_rx) = async_channel::unbounded::<UiEvent>();

    let state = Rc::new(RefCell::new(AppState {
        cfg,
        css_provider,
        window: window.clone(),
        toast_overlay,
        drive_combo,
        drive_info_row,
        iso_row,
        iso_format_row,
        btn_sha256,
        label_entry,
        mode_combo,
        bypass_switch,
        progress_bar,
        phase_label,
        pill_speed,
        pill_xfer,
        pill_eta,
        btn_burn,
        btn_rescan,
        btn_browse,
        drives: Vec::new(),
        selected_iso: None,
        is_burning: false,
        burn_cancel: None,
        pkexec_child: None,
        sha_session: None,
        ui_tx: ui_tx.clone(),
    }));

    // ── Async Channel Event Loop (0% CPU at idle) ──────────────────────────
    {
        let st = Rc::clone(&state);
        glib::MainContext::default().spawn_local(async move {
            while let Ok(ev) = ui_rx.recv().await {
                handle_ui_event(&st, ev);
            }
        });
    }

    // ── Actions (Theme, Settings, Verify SHA-256, About Developer) ─────────
    setup_window_actions(&state);

    // ── Drag & Drop ISO anywhere on window ─────────────────────────────────
    let drop_target = gtk::DropTarget::new(gio::File::static_type(), gdk::DragAction::COPY);
    {
        let box_ref = root_content.clone();
        drop_target.connect_enter(move |_, _, _| {
            box_ref.add_css_class("drop-active");
            gdk::DragAction::COPY
        });
    }
    {
        let box_ref = root_content.clone();
        drop_target.connect_leave(move |_| {
            box_ref.remove_css_class("drop-active");
        });
    }
    {
        let st = Rc::clone(&state);
        let box_ref = root_content.clone();
        drop_target.connect_drop(move |_, val, _, _| {
            box_ref.remove_css_class("drop-active");
            if st.borrow().is_burning {
                return false;
            }
            if let Ok(file) = val.get::<gio::File>() {
                if let Some(path) = file.path() {
                    start_iso_inspection(&st, path);
                    return true;
                }
            }
            false
        });
    }
    window.add_controller(drop_target);

    // ── Widget Signals ─────────────────────────────────────────────────────
    {
        let st = Rc::clone(&state);
        state.borrow().btn_rescan.connect_clicked(move |_| {
            trigger_drive_scan(&st);
        });
    }
    {
        let st = Rc::clone(&state);
        state
            .borrow()
            .drive_combo
            .connect_selected_notify(move |_| {
                sync_selected_drive_details(&st);
            });
    }
    {
        let st = Rc::clone(&state);
        state.borrow().btn_browse.connect_clicked(move |_| {
            open_iso_file_dialog(&st);
        });
    }
    {
        let st = Rc::clone(&state);
        state.borrow().btn_sha256.connect_clicked(move |_| {
            open_sha256_dialog(&st);
        });
    }
    {
        let st = Rc::clone(&state);
        state
            .borrow()
            .mode_combo
            .connect_selected_notify(move |_| {
                sync_bypass_sensitivity(&st);
            });
    }
    {
        let st = Rc::clone(&state);
        state.borrow().btn_burn.connect_clicked(move |_| {
            let burning = st.borrow().is_burning;
            if burning {
                cancel_active_burn(&st);
            } else {
                start_burn_flow(&st);
            }
        });
    }
    {
        let st = Rc::clone(&state);
        window.connect_close_request(move |win| {
            let is_burning = st.borrow().is_burning;
            if !is_burning {
                return glib::Propagation::Proceed;
            }
            let dlg = adw::AlertDialog::new(
                Some("Burn in Progress"),
                Some("Writing to the USB drive is still in progress. Closing now could corrupt the drive."),
            );
            dlg.add_response("stay", "Keep Running");
            dlg.set_default_response(Some("stay"));
            dlg.set_close_response("stay");
            dlg.choose(Some(win), Option::<&gio::Cancellable>::None, |_| {});
            glib::Propagation::Stop
        });
    }

    // Initial background drive scan
    trigger_drive_scan(&state);
    window.present();
}

fn make_telemetry_pill(text: &str) -> gtk::Label {
    let lbl = gtk::Label::new(Some(text));
    lbl.add_css_class("telemetry-pill");
    lbl
}

fn apply_theme_index(st: &Rc<RefCell<AppState>>, idx: usize, save: bool) {
    let mut s = st.borrow_mut();
    let clamped = idx % ALL_THEMES.len();
    let theme = StudioTheme::by_index(clamped);
    theme.apply_adwaita();
    s.css_provider.load_from_string(&theme.to_gtk_css());
    s.cfg.theme_index = clamped;
    if save {
        let _ = s.cfg.save();
    }
}

fn setup_window_actions(st: &Rc<RefCell<AppState>>) {
    let win = st.borrow().window.clone();
    let init_idx = st.borrow().cfg.theme_index.to_string();

    let act_theme = gio::SimpleAction::new_stateful(
        "theme",
        Some(glib::VariantTy::STRING),
        &init_idx.to_variant(),
    );
    {
        let st = Rc::clone(st);
        act_theme.connect_activate(move |action, param| {
            if let Some(val_str) = param.and_then(|v| v.get::<String>()) {
                if let Ok(idx) = val_str.parse::<usize>() {
                    action.set_state(&val_str.to_variant());
                    apply_theme_index(&st, idx, true);
                    let name = StudioTheme::by_index(idx).name;
                    st.borrow()
                        .toast_overlay
                        .add_toast(adw::Toast::new(&format!("Theme: {}", name)));
                }
            }
        });
    }
    win.add_action(&act_theme);

    let act_settings = gio::SimpleAction::new("settings", None);
    {
        let st = Rc::clone(st);
        let theme_act = act_theme.clone();
        act_settings.connect_activate(move |_, _| {
            open_settings_dialog(&st, &theme_act);
        });
    }
    win.add_action(&act_settings);

    let act_verify = gio::SimpleAction::new("verify_sha256", None);
    {
        let st = Rc::clone(st);
        act_verify.connect_activate(move |_, _| {
            open_sha256_dialog(&st);
        });
    }
    win.add_action(&act_verify);

    let act_about = gio::SimpleAction::new("about", None);
    {
        let st = Rc::clone(st);
        act_about.connect_activate(move |_, _| {
            open_about_dialog(&st);
        });
    }
    win.add_action(&act_about);
}

fn trigger_drive_scan(st: &Rc<RefCell<AppState>>) {
    let tx = {
        let s = st.borrow();
        if s.is_burning {
            return;
        }
        s.drive_info_row
            .set_subtitle("Scanning removable USB / SD devices...");
        s.ui_tx.clone()
    };
    thread::spawn(move || {
        let drives = engine::list_usb_drives().unwrap_or_default();
        let _ = tx.send_blocking(UiEvent::DrivesScanned(drives));
    });
}

fn sync_selected_drive_details(st: &Rc<RefCell<AppState>>) {
    let Ok(s) = st.try_borrow() else {
        return;
    };
    if s.drives.is_empty() {
        s.drive_info_row
            .set_subtitle("⚠️ No removable USB drive found. Plug one in and click Rescan.");
        return;
    }
    let idx = (s.drive_combo.selected() as usize).min(s.drives.len() - 1);
    let d = &s.drives[idx];
    let text = format!(
        "{}  •  {:.1} GB ({})  •  Verified Removable",
        d.device.display(),
        d.size_gb,
        d.hardware_label()
    );
    s.drive_info_row
        .set_subtitle(&glib::markup_escape_text(&text));
}

fn sync_bypass_sensitivity(st: &Rc<RefCell<AppState>>) {
    let (bypass_switch, sensitive, is_windows) = {
        let Ok(s) = st.try_borrow() else {
            return;
        };
        let mode_idx = s.mode_combo.selected();
        let is_win = match mode_idx {
            1 => true,
            2 => false,
            _ => s.selected_iso.as_ref().map(|i| i.is_windows).unwrap_or(true),
        };
        (s.bypass_switch.clone(), is_win && !s.is_burning, is_win)
    };
    bypass_switch.set_sensitive(sensitive);
    if !is_windows {
        bypass_switch.set_active(false);
    }
}

fn start_iso_inspection(st: &Rc<RefCell<AppState>>, path: PathBuf) {
    let tx = {
        let s = st.borrow();
        s.iso_row.set_title("Inspecting ISO image...");
        s.iso_row
            .set_subtitle(&glib::markup_escape_text(&path.display().to_string()));
        s.ui_tx.clone()
    };
    thread::spawn(move || {
        let res = engine::inspect_iso(&path).map_err(|e| e.to_string());
        let _ = tx.send_blocking(UiEvent::IsoInspected { path, result: res });
    });
}

fn open_iso_file_dialog(st: &Rc<RefCell<AppState>>) {
    let win = st.borrow().window.clone();
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Bootable Disk Images (*.iso, *.img)"));
    filter.add_suffix("iso");
    filter.add_suffix("img");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);

    let dlg = gtk::FileDialog::builder()
        .title("Select Linux or Windows ISO Image")
        .modal(true)
        .filters(&filters)
        .build();

    let st_ref = Rc::clone(st);
    dlg.open(Some(&win), Option::<&gio::Cancellable>::None, move |res| {
        if let Ok(file) = res {
            if let Some(path) = file.path() {
                start_iso_inspection(&st_ref, path);
            }
        }
    });
}

fn open_settings_dialog(st: &Rc<RefCell<AppState>>, theme_action: &gio::SimpleAction) {
    let (win, cfg_snapshot) = {
        let s = st.borrow();
        (s.window.clone(), s.cfg.clone())
    };

    let dlg = adw::PreferencesDialog::builder()
        .title("Settings / הגדרות")
        .content_width(480)
        .build();
    dlg.add_css_class("nextburn-dialog");

    let page = adw::PreferencesPage::new();

    // Appearance Group
    let grp_ui = adw::PreferencesGroup::builder()
        .title("Appearance / עיצוב")
        .build();
    let theme_names: Vec<&str> = ALL_THEMES.iter().map(|t| t.name).collect();
    let row_theme = adw::ComboRow::builder()
        .title("Studio Color Theme")
        .model(&gtk::StringList::new(&theme_names))
        .selected(cfg_snapshot.theme_index as u32)
        .build();
    grp_ui.add(&row_theme);
    page.add(&grp_ui);

    // Defaults & Burner Group
    let grp_burn = adw::PreferencesGroup::builder()
        .title("USB Burner Defaults")
        .build();

    let row_label = adw::EntryRow::builder().title("Default Volume Label").build();
    row_label.set_text(&cfg_snapshot.default_label);

    let row_bypass = adw::SwitchRow::builder()
        .title("Default Windows 11 Bypass")
        .subtitle("Auto-enable TPM / SecureBoot / RAM bypass when Windows ISO is loaded")
        .active(cfg_snapshot.win11_bypass_default)
        .build();

    let row_pkexec = adw::SwitchRow::builder()
        .title("Polkit (pkexec) Auto-Elevation")
        .subtitle("Prompt natively for admin password when burning without sudo")
        .active(cfg_snapshot.use_pkexec)
        .build();

    let sync_choices = ["16 MiB", "32 MiB (Recommended)", "64 MiB", "128 MiB"];
    let sync_sel = match cfg_snapshot.sync_interval_mb {
        16 => 0,
        64 => 2,
        128 => 3,
        _ => 1,
    };
    let row_sync = adw::ComboRow::builder()
        .title("Hardware Cache Flush Interval")
        .model(&gtk::StringList::new(&sync_choices))
        .selected(sync_sel)
        .build();

    grp_burn.add(&row_label);
    grp_burn.add(&row_bypass);
    grp_burn.add(&row_pkexec);
    grp_burn.add(&row_sync);
    page.add(&grp_burn);

    dlg.add(&page);

    {
        let st = Rc::clone(st);
        let theme_act = theme_action.clone();
        row_theme.connect_selected_notify(move |r| {
            let idx = r.selected() as usize;
            theme_act.set_state(&idx.to_string().to_variant());
            apply_theme_index(&st, idx, true);
        });
    }
    {
        let st = Rc::clone(st);
        row_label.connect_changed(move |r| {
            let val = r.text().trim().to_string();
            let mut s = st.borrow_mut();
            s.cfg.default_label = if val.is_empty() {
                "NEXTBURN".to_string()
            } else {
                val
            };
            let _ = s.cfg.save();
        });
    }
    {
        let st = Rc::clone(st);
        row_bypass.connect_active_notify(move |r| {
            let mut s = st.borrow_mut();
            s.cfg.win11_bypass_default = r.is_active();
            let _ = s.cfg.save();
        });
    }
    {
        let st = Rc::clone(st);
        row_pkexec.connect_active_notify(move |r| {
            let mut s = st.borrow_mut();
            s.cfg.use_pkexec = r.is_active();
            let _ = s.cfg.save();
        });
    }
    {
        let st = Rc::clone(st);
        row_sync.connect_selected_notify(move |r| {
            let mb = match r.selected() {
                0 => 16,
                2 => 64,
                3 => 128,
                _ => 32,
            };
            let mut s = st.borrow_mut();
            s.cfg.sync_interval_mb = mb;
            let _ = s.cfg.save();
        });
    }

    dlg.present(Some(&win));
}

fn open_sha256_dialog(st: &Rc<RefCell<AppState>>) {
    let (win, iso_opt, tx) = {
        let s = st.borrow();
        (s.window.clone(), s.selected_iso.clone(), s.ui_tx.clone())
    };

    let Some(iso) = iso_opt else {
        st.borrow()
            .toast_overlay
            .add_toast(adw::Toast::new("Select an ISO image first to verify SHA-256."));
        return;
    };

    let box_main = gtk::Box::new(gtk::Orientation::Vertical, 12);
    box_main.set_margin_top(18);
    box_main.set_margin_bottom(18);
    box_main.set_margin_start(18);
    box_main.set_margin_end(18);

    let lbl_file = gtk::Label::new(Some(&format!(
        "Image: {} ({:.2} GB)",
        iso.file_name, iso.size_gb
    )));
    lbl_file.set_halign(gtk::Align::Start);
    lbl_file.set_wrap(true);
    lbl_file.add_css_class("phase-title");

    let progress = gtk::ProgressBar::new();
    progress.set_fraction(0.0);

    let lbl_hash = gtk::Label::new(Some("Computing SHA-256 checksum..."));
    lbl_hash.set_halign(gtk::Align::Start);
    lbl_hash.set_selectable(true);
    lbl_hash.set_wrap(true);

    let entry_expected = gtk::Entry::builder()
        .placeholder_text("Paste expected SHA-256 hash from website to compare...")
        .build();

    let lbl_match = gtk::Label::new(Some("Waiting for checksum..."));
    lbl_match.set_halign(gtk::Align::Start);

    box_main.append(&lbl_file);
    box_main.append(&progress);
    box_main.append(&lbl_hash);
    box_main.append(&entry_expected);
    box_main.append(&lbl_match);

    let header = adw::HeaderBar::new();
    header.add_css_class("nextburn-header");
    let tb = adw::ToolbarView::new();
    tb.add_top_bar(&header);
    tb.set_content(Some(&box_main));

    let dlg = adw::Dialog::builder()
        .title("ISO SHA-256 Verification")
        .content_width(480)
        .child(&tb)
        .build();
    dlg.add_css_class("nextburn-dialog");

    let cancel = Arc::new(AtomicBool::new(false));
    let computed_hash = Rc::new(RefCell::new(None::<String>));

    {
        let lbl_match_ref = lbl_match.clone();
        let comp_ref = Rc::clone(&computed_hash);
        entry_expected.connect_changed(move |e| {
            update_sha_match_label(&comp_ref.borrow(), &e.text(), &lbl_match_ref);
        });
    }

    {
        let st_ref = Rc::clone(st);
        let cancel_ref = Arc::clone(&cancel);
        dlg.connect_closed(move |_| {
            cancel_ref.store(true, Ordering::Relaxed);
            st_ref.borrow_mut().sha_session = None;
        });
    }

    st.borrow_mut().sha_session = Some(ShaSession {
        lbl_hash,
        lbl_match,
        progress,
        entry_expected,
        computed_hash,
    });

    let iso_path = iso.path.clone();
    thread::spawn(move || {
        let res = engine::compute_file_sha256(&iso_path, &cancel, |frac| {
            let _ = tx.send_blocking(UiEvent::ShaProgress(frac));
        })
        .map_err(|e| e.to_string());
        let _ = tx.send_blocking(UiEvent::ShaDone(res));
    });

    dlg.present(Some(&win));
}

fn update_sha_match_label(actual: &Option<String>, expected_raw: &str, lbl: &gtk::Label) {
    let Some(actual_hex) = actual else {
        lbl.set_text("Computing SHA-256...");
        return;
    };
    let expected = expected_raw.trim().to_ascii_lowercase();
    if expected.is_empty() {
        lbl.set_text("Ready — paste official SHA-256 above to compare.");
    } else if expected == *actual_hex {
        lbl.set_text("✅ Verified Match! Checksum matches 100%.");
    } else {
        lbl.set_text("❌ Mismatch — checksum does not match!");
    }
}

fn open_about_dialog(st: &Rc<RefCell<AppState>>) {
    let win = st.borrow().window.clone();

    let header = adw::HeaderBar::new();
    header.add_css_class("nextburn-header");

    let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
    content.set_margin_top(16);
    content.set_margin_bottom(22);
    content.set_margin_start(22);
    content.set_margin_end(22);
    content.set_halign(gtk::Align::Fill);

    let icon = gtk::Image::from_icon_name("drive-removable-media-symbolic");
    icon.set_pixel_size(64);
    icon.add_css_class("accent");

    let hero = gtk::Label::new(Some("NextBurn V2.0"));
    hero.add_css_class("about-hero-title");

    let tagline = gtk::Label::new(Some(
        "Modern Rust + GTK 4 + libadwaita UEFI USB Creator\nBuilt for blazing speed, safety & zero bloat",
    ));
    tagline.set_justify(gtk::Justification::Center);
    tagline.set_wrap(true);

    let dev_card = gtk::Box::new(gtk::Orientation::Vertical, 8);
    dev_card.add_css_class("about-dev-card");

    let lbl_dev_role = gtk::Label::new(Some("Developer / אודות המפתח"));
    lbl_dev_role.set_halign(gtk::Align::Start);
    lbl_dev_role.add_css_class("dim-label");

    let lbl_dev_name = gtk::Label::new(Some("Shay Kadosh — Studio Desktop Suite"));
    lbl_dev_name.set_halign(gtk::Align::Start);
    lbl_dev_name.add_css_class("about-dev-name");

    let lbl_features = gtk::Label::new(Some(
        "• Windows 10/11 UEFI Dual-Partition (FAT32 Boot + NTFS Data)\n\
         • Optional Windows 11 TPM 2.0 / SecureBoot / RAM Bypass\n\
         • Linux Hybrid ISO Direct O_SYNC Streaming\n\
         • Polkit (pkexec) Safe Elevation + ISO SHA-256 Verifier\n\
         • Hardware Safety Lock (Shields /dev/sd* system mounts)",
    ));
    lbl_features.set_halign(gtk::Align::Start);
    lbl_features.set_wrap(true);

    dev_card.append(&lbl_dev_role);
    dev_card.append(&lbl_dev_name);
    dev_card.append(&lbl_features);

    let btn_ok = gtk::Button::builder().label("Close / סגור").build();
    btn_ok.add_css_class("pill");
    btn_ok.set_halign(gtk::Align::Center);

    content.append(&icon);
    content.append(&hero);
    content.append(&tagline);
    content.append(&dev_card);
    content.append(&btn_ok);

    let tb = adw::ToolbarView::new();
    tb.add_top_bar(&header);
    tb.set_content(Some(&content));

    let dlg = adw::Dialog::builder()
        .title("About NextBurn")
        .content_width(440)
        .child(&tb)
        .build();
    dlg.add_css_class("nextburn-dialog");

    {
        let d = dlg.clone();
        btn_ok.connect_clicked(move |_| {
            d.close();
        });
    }

    dlg.present(Some(&win));
}

fn start_burn_flow(st: &Rc<RefCell<AppState>>) {
    let (win, drive_opt, iso_opt, is_windows, label, bypass, use_pkexec, sync_mb) = {
        let s = st.borrow();
        let drive = if s.drives.is_empty() {
            None
        } else {
            let idx = (s.drive_combo.selected() as usize).min(s.drives.len() - 1);
            Some(s.drives[idx].clone())
        };
        let is_win = match s.mode_combo.selected() {
            1 => true,
            2 => false,
            _ => s.selected_iso.as_ref().map(|i| i.is_windows).unwrap_or(false),
        };
        let lbl = {
            let raw = s.label_entry.text().trim().to_string();
            if raw.is_empty() {
                "NEXTBURN".to_string()
            } else {
                raw
            }
        };
        (
            s.window.clone(),
            drive,
            s.selected_iso.clone(),
            is_win,
            lbl,
            s.bypass_switch.is_active(),
            s.cfg.use_pkexec,
            s.cfg.sync_interval_mb,
        )
    };

    let Some(drive) = drive_opt else {
        show_simple_alert(
            &win,
            "No Target Drive Selected",
            "Connect a removable USB flash drive or SD card and click Rescan.",
        );
        return;
    };
    let Some(iso) = iso_opt else {
        show_simple_alert(
            &win,
            "No ISO Image Selected",
            "Choose an ISO/IMG file with Browse... or drag & drop one onto the window.",
        );
        return;
    };

    if let Err(e) = engine::validate_iso_fits_drive(iso.size_bytes, drive.size_bytes, is_windows) {
        show_simple_alert(&win, "Drive Capacity Too Small", &e.to_string());
        return;
    }

    if !engine::is_root() && (!use_pkexec || (!engine::has_pkexec() && !engine::is_flatpak())) {
        show_simple_alert(
            &win,
            "Admin Privileges Required",
            "Polkit (pkexec) elevation is disabled or unavailable.\nEnable Polkit in Settings or run NextBurn with sudo.",
        );
        return;
    }

    let mode_text = if is_windows {
        "Windows 10/11 UEFI Dual-Partition (FAT32 + NTFS)"
    } else {
        "Linux Hybrid Raw Stream (O_SYNC)"
    };
    let body = format!(
        "ALL EXISTING DATA ON THIS DEVICE WILL BE PERMANENTLY ERASED!\n\n\
         Target Device: {} ({:.1} GB — {})\n\
         ISO Image: {} ({:.2} GB)\n\
         Write Mode: {}",
        drive.device.display(),
        drive.size_gb,
        drive.hardware_label(),
        iso.file_name,
        iso.size_gb,
        mode_text
    );

    let confirm = adw::AlertDialog::new(Some("⚠️ Erase USB & Start Burn?"), Some(&body));
    confirm.add_responses(&[("cancel", "Cancel"), ("burn", "Erase & Burn")]);
    confirm.set_response_appearance("burn", adw::ResponseAppearance::Destructive);
    confirm.set_default_response(Some("cancel"));
    confirm.set_close_response("cancel");

    let st_ref = Rc::clone(st);
    confirm.choose(Some(&win), Option::<&gio::Cancellable>::None, move |resp| {
        if resp == "burn" {
            launch_burn_worker(
                &st_ref,
                iso.path,
                drive.device,
                is_windows,
                label,
                bypass,
                sync_mb,
            );
        }
    });
}

fn launch_burn_worker(
    st: &Rc<RefCell<AppState>>,
    iso_path: PathBuf,
    dev_path: PathBuf,
    is_windows: bool,
    label: String,
    bypass: bool,
    sync_mb: u64,
) {
    let cancel = Arc::new(AtomicBool::new(false));
    let child_holder: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
    let tx = {
        let mut s = st.borrow_mut();
        s.is_burning = true;
        s.burn_cancel = Some(Arc::clone(&cancel));
        s.pkexec_child = Some(Arc::clone(&child_holder));
        set_inputs_sensitive(&s, false);
        s.btn_burn.set_label("⏹  Cancel / בטל");
        s.btn_burn.remove_css_class("suggested-action");
        s.btn_burn.add_css_class("destructive-action");
        s.progress_bar.set_fraction(0.02);
        s.phase_label.set_text("Starting burn worker...");
        s.pill_speed.set_text("Speed: -- MB/s");
        s.pill_xfer.set_text("0.00 / 0.00 GB");
        s.pill_eta.set_text("ETA: --:--");
        s.ui_tx.clone()
    };

    if engine::is_root() {
        let sync_bytes = sync_mb.clamp(4, 256) * 1024 * 1024;
        thread::spawn(move || {
            let (mpsc_tx, mpsc_rx) = std::sync::mpsc::channel::<BurnProgress>();
            let tx_fwd = tx.clone();
            let fwd = thread::spawn(move || {
                while let Ok(p) = mpsc_rx.recv() {
                    let is_done = p.is_done;
                    let _ = tx_fwd.send_blocking(UiEvent::BurnTick(p));
                    if is_done {
                        break;
                    }
                }
            });

            let res = if is_windows {
                engine::burn_windows_iso(
                    &iso_path,
                    &dev_path,
                    &label,
                    bypass,
                    sync_bytes,
                    &cancel,
                    mpsc_tx.clone(),
                )
            } else {
                engine::burn_raw_iso(&iso_path, &dev_path, sync_bytes, &cancel, mpsc_tx.clone())
            };
            if let Err(e) = res {
                let _ = mpsc_tx.send(BurnProgress::failed("Burn Failed", &e.to_string()));
            }
            drop(mpsc_tx);
            let _ = fwd.join();
        });
    } else {
        // Run privileged CLI child via pkexec streaming NEXTBURN_JSON lines
        thread::spawn(move || {
            let exe = find_nextburn_cli_executable();
            let mode_flag = if is_windows { "--windows" } else { "--raw" };
            let sync_str = sync_mb.clamp(4, 256).to_string();

            let mut args: Vec<String> = Vec::new();
            let program = if engine::is_flatpak() {
                args.push("--host".to_string());
                args.push("pkexec".to_string());
                "/app/bin/nextburn".to_string()
            } else {
                args.push(exe.to_string_lossy().to_string());
                "pkexec".to_string()
            };
            if engine::is_flatpak() {
                args.push("/app/bin/nextburn".to_string());
            }
            args.extend([
                "burn".to_string(),
                "--iso".to_string(),
                iso_path.to_string_lossy().to_string(),
                "--device".to_string(),
                dev_path.to_string_lossy().to_string(),
                mode_flag.to_string(),
                "--label".to_string(),
                label,
                "--sync-mb".to_string(),
                sync_str,
                "--json-progress".to_string(),
            ]);
            if bypass && is_windows {
                args.push("--win11-bypass".to_string());
            }

            let spawn_res = Command::new(&program)
                .args(&args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn();

            let mut child = match spawn_res {
                Ok(c) => c,
                Err(e) => {
                    let _ = tx.send_blocking(UiEvent::BurnTick(BurnProgress::failed(
                        "Polkit Launch Failed",
                        &e.to_string(),
                    )));
                    return;
                }
            };

            let stdout = child.stdout.take();
            let stderr = child.stderr.take();
            if let Ok(mut guard) = child_holder.lock() {
                *guard = Some(child);
            }

            let mut saw_done = false;
            if let Some(out) = stdout {
                let reader = BufReader::new(out);
                for line in reader.lines().map_while(Result::ok) {
                    if let Some(json_str) = line.strip_prefix("NEXTBURN_JSON:") {
                        if let Ok(prog) = serde_json::from_str::<BurnProgress>(json_str) {
                            if prog.is_done {
                                saw_done = true;
                            }
                            let _ = tx.send_blocking(UiEvent::BurnTick(prog));
                        }
                    }
                }
            }

            let status = if let Ok(mut guard) = child_holder.lock() {
                guard.take().and_then(|mut c| c.wait().ok())
            } else {
                None
            };

            if !saw_done {
                let err_msg = if cancel.load(Ordering::Relaxed) {
                    "Burn operation cancelled by user.".to_string()
                } else {
                    let mut stderr_text = String::new();
                    if let Some(mut se) = stderr {
                        use std::io::Read as _;
                        let _ = se.read_to_string(&mut stderr_text);
                    }
                    let trimmed = stderr_text.trim();
                    if trimmed.is_empty() {
                        format!("Privileged helper exited ({:?})", status)
                    } else {
                        trimmed.to_string()
                    }
                };
                let _ = tx.send_blocking(UiEvent::BurnTick(BurnProgress::failed(
                    "Burn Aborted",
                    &err_msg,
                )));
            }
        });
    }
}

fn find_nextburn_cli_executable() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let sibling = dir.join("nextburn");
            if sibling.is_file() {
                return sibling;
            }
        }
    }
    PathBuf::from("nextburn")
}

fn cancel_active_burn(st: &Rc<RefCell<AppState>>) {
    let s = st.borrow();
    if let Some(ref c) = s.burn_cancel {
        c.store(true, Ordering::Relaxed);
    }
    if let Some(ref holder) = s.pkexec_child {
        if let Ok(mut guard) = holder.lock() {
            if let Some(ref mut child) = *guard {
                let _ = child.kill();
            }
        }
    }
    s.phase_label.set_text("Cancelling burn operation...");
}

fn set_inputs_sensitive(s: &AppState, enabled: bool) {
    s.drive_combo.set_sensitive(enabled);
    s.btn_rescan.set_sensitive(enabled);
    s.btn_browse.set_sensitive(enabled);
    s.label_entry.set_sensitive(enabled);
    s.mode_combo.set_sensitive(enabled);
    s.btn_sha256.set_sensitive(enabled && s.selected_iso.is_some());
    if !enabled {
        s.bypass_switch.set_sensitive(false);
    }
}

fn handle_ui_event(st: &Rc<RefCell<AppState>>, ev: UiEvent) {
    match ev {
        UiEvent::DrivesScanned(drives) => {
            let (drive_combo, labels): (adw::ComboRow, Vec<String>) = {
                let mut s = st.borrow_mut();
                s.drives = drives;
                let lbls = if s.drives.is_empty() {
                    Vec::new()
                } else {
                    s.drives.iter().map(|d| d.display_name()).collect()
                };
                (s.drive_combo.clone(), lbls)
            };
            // Update ComboRow model outside AppState borrow so notify::selected never re-enters borrow_mut
            if labels.is_empty() {
                drive_combo.set_model(Some(&gtk::StringList::new(&["No USB drives detected"])));
            } else {
                let refs: Vec<&str> = labels.iter().map(|l| l.as_str()).collect();
                drive_combo.set_model(Some(&gtk::StringList::new(&refs)));
                drive_combo.set_selected(0);
            }
            sync_selected_drive_details(st);
        }
        UiEvent::IsoInspected { path, result } => {
            match result {
                Ok(info) => {
                    let (iso_row, iso_fmt_row, btn_sha, bypass_sw, toast_ov, file_name, sub_str, os_lbl, bypass_on, is_burning) = {
                        let mut s = st.borrow_mut();
                        let fname = info.file_name.clone();
                        let sub = format!("{:.2} GB  •  {}", info.size_gb, path.display());
                        let os = info.os_label.clone();
                        let bon = info.is_windows && s.cfg.win11_bypass_default;
                        let burning = s.is_burning;
                        let rows = (
                            s.iso_row.clone(),
                            s.iso_format_row.clone(),
                            s.btn_sha256.clone(),
                            s.bypass_switch.clone(),
                            s.toast_overlay.clone(),
                            fname,
                            sub,
                            os,
                            bon,
                            burning,
                        );
                        s.selected_iso = Some(info);
                        rows
                    };
                    iso_row.set_title(&glib::markup_escape_text(&file_name));
                    iso_row.set_subtitle(&glib::markup_escape_text(&sub_str));
                    iso_fmt_row.set_subtitle(&glib::markup_escape_text(&os_lbl));
                    btn_sha.set_sensitive(!is_burning);
                    bypass_sw.set_active(bypass_on);
                    toast_ov.add_toast(adw::Toast::new("ISO image inspected & ready"));
                    sync_bypass_sensitivity(st);
                }
                Err(err) => {
                    let (win, iso_row) = {
                        let s = st.borrow();
                        (s.window.clone(), s.iso_row.clone())
                    };
                    iso_row.set_title("No ISO image selected");
                    iso_row.set_subtitle("Supports Windows 10/11 UEFI &amp; Linux Hybrid ISOs");
                    show_simple_alert(&win, "Invalid ISO File", &err);
                }
            }
        }
        UiEvent::BurnTick(prog) => {
            let mut s = st.borrow_mut();
            s.progress_bar.set_fraction(prog.fraction as f64);
            s.phase_label.set_text(&prog.phase);

            if prog.total_bytes > 0 {
                let written_gb = prog.bytes_written as f64 / 1_000_000_000.0;
                let total_gb = prog.total_bytes as f64 / 1_000_000_000.0;
                let eta_min = prog.eta_secs / 60;
                let eta_sec = prog.eta_secs % 60;
                s.pill_speed
                    .set_text(&format!("Speed: {:.1} MB/s", prog.speed_mb_s));
                s.pill_xfer
                    .set_text(&format!("{:.2} / {:.2} GB", written_gb, total_gb));
                s.pill_eta
                    .set_text(&format!("ETA: {:02}:{:02}", eta_min, eta_sec));
            }

            if prog.is_done {
                s.is_burning = false;
                s.burn_cancel = None;
                s.pkexec_child = None;
                set_inputs_sensitive(&s, true);
                s.btn_burn.set_label("🔥  START / צרוב כעת");
                s.btn_burn.remove_css_class("destructive-action");
                s.btn_burn.add_css_class("suggested-action");

                let win = s.window.clone();
                if let Some(err) = prog.error {
                    s.phase_label.set_text("Burn failed or cancelled.");
                    drop(s);
                    sync_bypass_sensitivity(st);
                    show_simple_alert(&win, "Burn Failed", &err);
                } else {
                    s.progress_bar.set_fraction(1.0);
                    s.phase_label
                        .set_text("✅ Burn complete! All partitions unmounted safely.");
                    drop(s);
                    sync_bypass_sensitivity(st);
                    show_simple_alert(
                        &win,
                        "USB Drive Ready!",
                        "Your bootable USB drive was created, synced, and safely unmounted.\nYou may now unplug the drive.",
                    );
                }
            }
        }
        UiEvent::ShaProgress(frac) => {
            let s = st.borrow();
            if let Some(ref sess) = s.sha_session {
                sess.progress.set_fraction(frac as f64);
            }
        }
        UiEvent::ShaDone(res) => {
            let s = st.borrow();
            if let Some(ref sess) = s.sha_session {
                match res {
                    Ok(hex) => {
                        sess.progress.set_fraction(1.0);
                        sess.lbl_hash.set_text(&format!("SHA-256: {}", hex));
                        *sess.computed_hash.borrow_mut() = Some(hex);
                        update_sha_match_label(
                            &sess.computed_hash.borrow(),
                            &sess.entry_expected.text(),
                            &sess.lbl_match,
                        );
                    }
                    Err(e) => {
                        sess.lbl_hash.set_text(&format!("Checksum error: {}", e));
                    }
                }
            }
        }
    }
}

fn show_simple_alert(win: &adw::ApplicationWindow, heading: &str, body: &str) {
    let dlg = adw::AlertDialog::new(Some(heading), Some(body));
    dlg.add_response("ok", "OK");
    dlg.set_default_response(Some("ok"));
    dlg.set_close_response("ok");
    dlg.choose(Some(win), Option::<&gio::Cancellable>::None, |_| {});
}
