use revault_core::open::OpenRequest;
use revault_core::Error;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

/// Requests from the OS file manager that the frontend has not taken yet.
/// Kept here, not only emitted, so a cold start (before the webview listens)
/// loses nothing.
#[derive(Default)]
pub struct PendingOpens(Mutex<Vec<OpenRequest>>);

/// Queues a validated request, tells the frontend, and brings the window up.
pub fn queue(app: &AppHandle, request: Option<OpenRequest>) {
    let Some(request) = request else { return };
    let state = app.state::<PendingOpens>();
    state
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(request);
    let _ = app.emit("open-paths", ());
    // Not in e2e runs: the test window stays hidden and unfocused.
    #[cfg(not(feature = "e2e"))]
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[tauri::command]
pub fn take_open_requests(state: State<'_, PendingOpens>) -> Result<Vec<OpenRequest>, Error> {
    Ok(std::mem::take(
        &mut *state.0.lock().unwrap_or_else(|e| e.into_inner()),
    ))
}
