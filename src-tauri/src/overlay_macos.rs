//! The overlay window on macOS. Tauri's own `always on top` is not enough there:
//! a game in fullscreen has a Space of its own, and a normal window of another
//! app never shows on it. Three things are needed: the window may join every
//! Space and stand beside a fullscreen window, it sits at the level of a screen
//! saver, and the app counts as an accessory (no Dock icon) while a game is on.
//! The last is what macOS has required since 10.14, and what Electron does too.
//!
//! The TAB key can only be read with the Accessibility permission. macOS ties
//! that to one exact build, so after an update the switch may look on in System
//! Settings while the app has no access.

use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior, NSWindowOcclusionState};
use tauri::{ActivationPolicy, AppHandle, Manager};

/// NSScreenSaverWindowLevel.
const LEVEL: isize = 1000;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
}

/// Whether the app may read the keyboard while another app is in front. Never
/// prompts, and notices at once when the user allows it.
pub fn keyboard_allowed() -> bool {
    unsafe { AXIsProcessTrusted() != 0 }
}

/// Runs `f` with the overlay's window on the main thread, as AppKit wants.
fn with_window(app: &AppHandle, f: impl FnOnce(&NSWindow) + Send + 'static) {
    let Some(window) = app.get_webview_window("overlay") else { return };
    let _ = app.run_on_main_thread(move || {
        let Ok(ptr) = window.ns_window() else { return };
        if ptr.is_null() {
            return;
        }
        // Safety: Tauri's own window, alive as long as `window` is.
        f(unsafe { &*(ptr as *const NSWindow) });
    });
}

/// A game starts or is over.
pub fn game(app: &AppHandle, on: bool) {
    let policy = if on { ActivationPolicy::Accessory } else { ActivationPolicy::Regular };
    if let Err(e) = app.set_activation_policy(policy) {
        log::warn!("Overlay: could not change the activation policy: {e}");
    }
    if on {
        with_window(app, |w| {
            w.setCollectionBehavior(
                NSWindowCollectionBehavior::CanJoinAllSpaces
                    | NSWindowCollectionBehavior::FullScreenAuxiliary
                    | NSWindowCollectionBehavior::Stationary
                    | NSWindowCollectionBehavior::IgnoresCycle,
            );
            w.setLevel(LEVEL);
        });
    }
}

/// Shows it without making it the key window, so the game keeps the keyboard.
pub fn set_visible(app: &AppHandle, visible: bool) {
    with_window(app, move |w| {
        if visible {
            w.orderFrontRegardless();
        } else {
            w.orderOut(None);
        }
    });
}

/// Logs whether macOS really draws the window, which tells a missing
/// permission from a game that covers everything.
pub fn log_on_screen(app: &AppHandle) {
    with_window(app, |w| {
        let seen = w.occlusionState().contains(NSWindowOcclusionState::Visible);
        log::info!("Overlay shown: {}", if seen { "on screen" } else { "covered by the game or on another Space" });
    });
}
