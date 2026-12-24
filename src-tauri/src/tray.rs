//! The icon in the Windows notification area, and what closing the window does.
//!
//! Closing used to leave the app running with no window to bring back: the
//! hidden overlay window kept it alive, and a second start only looks for the
//! main window. Now the window is hidden and the icon brings it back, or, with
//! the setting off, the app really quits.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Window, WindowEvent};

/// The setting: closing the window keeps the app in the tray.
static KEEP: AtomicBool = AtomicBool::new(true);
/// The icon exists. Without it a hidden window could not be reached.
static READY: AtomicBool = AtomicBool::new(false);

pub fn set_keep(keep: bool) {
    KEEP.store(keep, Ordering::Relaxed);
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open QueryLoL", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    let Some(icon) = app.default_window_icon().cloned() else {
        log::warn!("tray: no icon to show");
        return Ok(());
    };
    TrayIconBuilder::with_id("querylol")
        .icon(icon)
        .tooltip("QueryLoL")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "quit" => {
                log::info!("quit from the tray");
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    READY.store(true, Ordering::Relaxed);
    Ok(())
}

/// Handles the main window being closed. `hidden` runs when it went to the tray.
pub fn on_window_event(window: &Window, event: &WindowEvent, hidden: impl FnOnce(&AppHandle)) {
    let WindowEvent::CloseRequested { api, .. } = event else { return };
    if window.label() != "main" {
        return;
    }
    if KEEP.load(Ordering::Relaxed) && READY.load(Ordering::Relaxed) && window.hide().is_ok() {
        api.prevent_close();
        hidden(window.app_handle());
    } else {
        log::info!("window closed: quitting");
        window.app_handle().exit(0);
    }
}
