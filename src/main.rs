#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
// Checking Send for Veilid 0.6's WebTransport futures exceeds rustc's default depth.
#![recursion_limit = "256"]

mod buddy_icons;
mod classic;
mod icon_transfer;
mod model;
mod network;
mod session_lock;
mod ui;
mod updates;
mod vault;
use anyhow::{Context, Result};
use eframe::egui;
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, LazyLock},
};

fn vaim_viewport() -> egui::ViewportBuilder {
    static ICON: LazyLock<Arc<egui::IconData>> = LazyLock::new(|| {
        Arc::new(
            eframe::icon_data::from_png_bytes(include_bytes!("assets/app-icon/vaim.png"))
                .expect("embedded VAIM app icon must be a valid PNG"),
        )
    });
    egui::ViewportBuilder::default()
        .with_icon(Arc::clone(&ICON))
        .with_app_id("org.vaim")
}

#[cfg(target_os = "macos")]
fn install_window_menu(cc: &eframe::CreationContext<'_>) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    extern "C" {
        fn vaim_install_window_menu(view: *mut std::ffi::c_void);
    }
    if let Ok(handle) = cc.window_handle() {
        if let RawWindowHandle::AppKit(mac) = handle.as_raw() {
            // eframe creates the root view on the main thread. AppKit keeps
            // only a weak reference to its window after this call.
            unsafe { vaim_install_window_menu(mac.ns_view.as_ptr()) };
        }
    }
}

fn main() -> Result<()> {
    if std::env::args()
        .skip(1)
        .any(|arg| matches!(arg.as_str(), "--version" | "-V"))
    {
        println!("VAIM {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let preview = std::env::args()
        .any(|a| a == "--demo")
        .then(tempfile::tempdir)
        .transpose()?;
    let dir = preview
        .as_ref()
        .map(|p| p.path().to_owned())
        .or_else(|| std::env::var_os("VAIM_PROFILE_DIR").map(PathBuf::from))
        .or_else(|| {
            directories::ProjectDirs::from("org", "VAIM", "VAIM")
                .map(|p| p.data_local_dir().to_owned())
        })
        .context("No local profile folder")?;
    fs::create_dir_all(&dir)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("session.lock"))?;
    fs2::FileExt::try_lock_exclusive(&lock).context("VAIM already has this profile open")?;
    let path = dir.join("profile.json");
    let existing = vault::inspect(&path).context("Cannot read VAIM profile")?;
    let mut app = ui::App::from_profile(path, existing);
    let watch_lock = preview.is_none();
    if preview.is_some() {
        app.preview();
    }
    let options = eframe::NativeOptions {
        viewport: vaim_viewport()
            .with_inner_size([275., 450.])
            .with_min_inner_size([250., 345.]),
        ..Default::default()
    };
    eframe::run_native(
        "VAIM — Sign On",
        options,
        Box::new(move |cc| {
            #[cfg(target_os = "macos")]
            install_window_menu(cc);
            if watch_lock {
                session_lock::install(&cc.egui_ctx);
            }
            classic::theme(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    drop(lock);
    updates::restart()
}
