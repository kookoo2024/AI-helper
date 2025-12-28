//! ZenFlow AI - Smart Context Assistant
//! Main library with global hooks and Tauri integration

mod context;

use context::{get_click_context, ClickContext};
use rdev::{listen, Event, EventType, Button};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc;

/// Detection modes supported by the assistant
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum DetectionMode {
    Instant,    // Trigger on any left click release
    LongPress,  // Trigger only if held for > 600ms
}

/// Global application state
struct AppState {
    mode: RwLock<DetectionMode>,
    auto_follow: RwLock<bool>,
    last_auto_move: RwLock<Instant>,
}

/// Mouse event internal data
#[derive(Debug, Clone)]
enum MouseAction {
    Press(i32, i32, Instant),
    Release(i32, i32, Instant),
}

/// Start the global mouse hook
fn start_mouse_hook(tx: mpsc::UnboundedSender<MouseAction>) {
    thread::spawn(move || {
        let callback = move |event: Event| {
            match event.event_type {
                EventType::ButtonPress(Button::Left) => {
                    let (x, y) = get_cursor_position();
                    let _ = tx.send(MouseAction::Press(x, y, Instant::now()));
                }
                EventType::ButtonRelease(Button::Left) => {
                    let (x, y) = get_cursor_position();
                    let _ = tx.send(MouseAction::Release(x, y, Instant::now()));
                }
                _ => {}
            }
        };

        if let Err(error) = listen(callback) {
            eprintln!("Error starting mouse hook: {:?}", error);
        }
    });
}

/// Get current cursor position using Windows API
fn get_cursor_position() -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    use windows::Win32::Foundation::POINT;
    unsafe {
        let mut point = POINT { x: 0, y: 0 };
        let _ = GetCursorPos(&mut point);
        (point.x, point.y)
    }
}

/// Process mouse events and trigger window display
async fn process_mouse_events(
    mut rx: mpsc::UnboundedReceiver<MouseAction>,
    app_handle: AppHandle,
) {
    let mut last_press: Option<(i32, i32, Instant)> = None;

    while let Some(action) = rx.recv().await {
        let state = app_handle.state::<AppState>();
        let mode = *state.mode.read().unwrap();

        match action {
            MouseAction::Press(x, y, time) => {
                last_press = Some((x, y, time));
                
                // Hide window immediately when a new click starts elsewhere
                if let Some(window) = app_handle.get_webview_window("main") {
                    // Check if the click is inside the current window's boundaries
                    if let (Ok(pos), Ok(size), Ok(is_visible)) = (window.outer_position(), window.outer_size(), window.is_visible()) {
                        if is_visible {
                            let wx = pos.x;
                            let wy = pos.y;
                            let ww = size.width as i32;
                            let wh = size.height as i32;

                            // If clicking inside the window, don't hide it and don't trigger new detection
                            if x >= wx && x <= wx + ww && y >= wy && y <= wy + wh {
                                last_press = None; 
                                continue;
                            }
                        }
                    }
                    let _ = window.hide();
                }
            }
            MouseAction::Release(x, y, time) => {
                if let Some((px, py, ptime)) = last_press.take() {
                    let duration = time.duration_since(ptime);
                    
                    let should_trigger = match mode {
                        DetectionMode::Instant => true,
                        DetectionMode::LongPress => duration >= Duration::from_millis(600),
                    };

                    if should_trigger {
                        // Use press position for better context accuracy
                        trigger_detection(px, py, &app_handle).await;
                    }
                    // If not triggered (e.g. short click in long press mode), window remains hidden from Press
                }
            }
        }
    }
}

async fn trigger_detection(x: i32, y: i32, app_handle: &AppHandle) {
    let context = tokio::task::spawn_blocking(move || {
        get_click_context(x, y)
    })
    .await
    .unwrap_or_else(|_| ClickContext {
        x, y, process_name: "Error".into(), window_title: "".into(),
        app_type: context::AppType::Unknown, control_type: context::ControlType::Unknown, is_input_field: false,
    });

    if context.process_name.to_lowercase().contains("zenflow") { return; }

    let _ = app_handle.emit("click-context", &context);

    if let Some(window) = app_handle.get_webview_window("main") {
        if context.is_input_field {
            let state = app_handle.state::<AppState>();
            let follow = *state.auto_follow.read().unwrap();
            
            if follow {
                let mut last_move = state.last_auto_move.write().unwrap();
                *last_move = Instant::now();
                let _ = window.set_position(tauri::Position::Physical(
                    tauri::PhysicalPosition::new(context.x + 20, context.y + 20)
                ));
            }
            let _ = window.show();
        } else {
            let _ = window.hide();
        }
    }
}

#[tauri::command]
fn get_mode(state: tauri::State<'_, AppState>) -> DetectionMode {
    *state.mode.read().unwrap()
}

#[tauri::command]
fn get_auto_follow(state: tauri::State<'_, AppState>) -> bool {
    *state.auto_follow.read().unwrap()
}

#[tauri::command]
fn set_auto_follow(follow: bool, state: tauri::State<'_, AppState>) {
    let mut f = state.auto_follow.write().unwrap();
    *f = follow;
}

#[tauri::command]
fn set_mode(mode: DetectionMode, state: tauri::State<'_, AppState>) {
    let mut m = state.mode.write().unwrap();
    *m = mode;
}

#[tauri::command]
fn hide_window(window: tauri::Window) {
    let _ = window.hide();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState { 
        mode: RwLock::new(DetectionMode::Instant),
        auto_follow: RwLock::new(true),
        last_auto_move: RwLock::new(Instant::now()),
    };
    let (tx, rx) = mpsc::unbounded_channel();
    start_mouse_hook(tx);

    tauri::Builder::default()
        .manage(state)
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![hide_window, get_mode, set_mode, get_auto_follow, set_auto_follow])
        .setup(|app| {
            let handle = app.handle().clone();
            
            // Listen for window move to detect manual dragging
            if let Some(window) = app.get_webview_window("main") {
                let h = handle.clone();
                window.on_window_event(move |event| {
                    if let tauri::WindowEvent::Moved(_) = event {
                        let state = h.state::<AppState>();
                        let last_move = *state.last_auto_move.read().unwrap();
                        // If moved more than 200ms after an auto-move, it's likely manual
                        if last_move.elapsed() > Duration::from_millis(200) {
                            let mut auto_follow = state.auto_follow.write().unwrap();
                            if *auto_follow {
                                *auto_follow = false;
                                let _ = h.emit("auto-follow-changed", false);
                            }
                        }
                    }
                });
            }

            tauri::async_runtime::spawn(async move {
                process_mouse_events(rx, handle).await;
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
