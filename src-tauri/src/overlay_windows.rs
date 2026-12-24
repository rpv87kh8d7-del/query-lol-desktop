//! Showing the overlay without disturbing the game (Windows).

use windows::core::w;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Shows or hides a window without activating it. Tauri's `show` takes the
/// focus, and a game in full screen minimizes when it loses that.
pub fn set_visible(hwnd: HWND, visible: bool) {
    let show = if visible { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, show | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

/// Whether the game is the window in front. True when it cannot be found, so
/// a renamed window never hides the overlay for good.
pub fn game_in_front() -> bool {
    unsafe {
        match FindWindowW(w!("RiotWindowClass"), None) {
            Ok(game) if !game.is_invalid() => GetForegroundWindow() == game,
            _ => true,
        }
    }
}
