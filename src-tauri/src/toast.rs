//! The small note shown over the game after the save hotkey ("Saved"), and by the tray for the
//! tray's update check (ui/toast.html).

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tauri::{AppHandle, LogicalPosition, Manager, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "toast";
const WIDTH: f64 = 280.0;
const HEIGHT: f64 = 56.0;
/// From the edges of the screen's free area, by the tray.
const TRAY_MARGIN: f64 = 8.0;

/// Counts toasts shown, so a closing timer leaves a newer toast alone.
static SHOWN: AtomicU64 = AtomicU64::new(0);

/// Where a toast shows.
#[derive(Clone, Copy)]
pub enum Place {
    /// Top center of the main display: over the game, where "Saved" belongs.
    OverGame,
    /// Bottom right, just above the taskbar: where the eye is after picking something in the tray.
    ByTray,
}

/// Shows `text` at the top center of the main display for 1.5 seconds, without taking focus.
pub fn show(app: &AppHandle, text: &str) {
    show_at(app, text, Place::OverGame, Duration::from_millis(1500));
}

/// Shows `text` at `place` for `hold`, then closes it, unless a newer toast replaces it first (that
/// one takes the place and time it was given). Never takes focus.
pub fn show_at(app: &AppHandle, text: &str, place: Place, hold: Duration) {
    let id = SHOWN.fetch_add(1, Ordering::SeqCst) + 1;
    let (x, y) = position(app, place);
    let mut url = tauri::Url::parse("http://x/").unwrap();
    url.query_pairs_mut()
        .append_pair("text", text)
        .append_pair("hold", &hold.as_millis().to_string())
        .append_pair("align", if matches!(place, Place::ByTray) { "end" } else { "center" });
    let query = url.query().unwrap_or_default().to_string();
    // Still showing: put the new text in it. A new window with the same label can't be built until
    // the old one is fully gone.
    if let Some(window) = app.get_webview_window(LABEL) {
        let shown = window.url().and_then(|mut url| {
            url.set_query(Some(&query));
            window.navigate(url)
        });
        if shown.is_ok() {
            let _ = window.set_position(LogicalPosition::new(x, y));
            close_later(app, id, hold);
            return;
        }
        let _ = window.destroy();
    }
    let page = format!("toast.html?{query}");
    let built = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(page.into()))
        .title(text)
        .inner_size(WIDTH, HEIGHT)
        .position(x, y)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        // Never take keyboard focus from the game.
        .focused(false)
        .focusable(false)
        .build();
    match built {
        Ok(window) => {
            if let Ok(hwnd) = window.hwnd() {
                crate::win::exclude_from_capture(hwnd.0); // it sits over the game, so keep it out of clips
            }
        }
        Err(e) => {
            crate::log(&format!("Couldn't show the toast: {e}"));
            return;
        }
    }
    close_later(app, id, hold);
}

/// Where the toast's window goes at `place`, in logical pixels.
fn position(app: &AppHandle, place: Place) -> (f64, f64) {
    let Ok(Some(monitor)) = app.primary_monitor() else { return (0.0, 40.0) };
    let scale = monitor.scale_factor();
    match place {
        Place::OverGame => (
            monitor.position().x as f64 / scale + (monitor.size().width as f64 / scale - WIDTH) / 2.0,
            monitor.position().y as f64 / scale + 40.0,
        ),
        // The work area leaves out the taskbar, so this sits just above it.
        Place::ByTray => {
            let area = monitor.work_area();
            (
                (area.position.x as f64 + area.size.width as f64) / scale - WIDTH - TRAY_MARGIN,
                (area.position.y as f64 + area.size.height as f64) / scale - HEIGHT - TRAY_MARGIN,
            )
        }
    }
}

/// Closes the toast after `hold`, unless a newer one has replaced it by then.
fn close_later(app: &AppHandle, id: u64, hold: Duration) {
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(hold);
        if SHOWN.load(Ordering::SeqCst) == id {
            if let Some(window) = app.get_webview_window(LABEL) {
                let _ = window.destroy();
            }
        }
    });
}
