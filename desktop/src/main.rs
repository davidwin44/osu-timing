#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Tauri shell around the Rattle backend in `../src`. The `.rt` modules are
//! written in Rattle's Rust dialect, so Rust's Windows compiler builds them
//! here unchanged. This file only connects them to the web interface.

#[path = "../../src/auto_apply.rt"]
mod auto_apply;
#[path = "../../src/beatmap.rt"]
mod beatmap;
#[path = "../../src/calibration.rt"]
mod calibration;
#[path = "../../src/curve.rt"]
mod curve;
#[path = "../../src/history.rt"]
mod history;
#[path = "../../src/json.rt"]
mod json;
#[path = "../../src/library.rt"]
mod library;
#[path = "../../src/live.rt"]
mod live;
#[path = "../../src/lzma.rt"]
mod lzma;
#[path = "../../src/md5.rt"]
mod md5;
#[path = "../../src/osudb.rt"]
mod osudb;
#[path = "../../src/pp.rt"]
mod pp;
#[path = "../../src/ppdiff.rt"]
mod ppdiff;
#[path = "../../src/ppmap.rt"]
mod ppmap;
#[path = "../../src/ppperf.rt"]
mod ppperf;
#[path = "../../src/replay.rt"]
mod replay;
#[allow(dead_code)] // The text report belongs to the Rattle command line.
#[path = "../../src/service.rt"]
mod service;
#[path = "../../src/settings.rt"]
mod settings;
#[path = "../../src/storage.rt"]
mod storage;
#[path = "../../src/timing.rt"]
mod timing;
#[path = "../../src/watch.rt"]
mod watch;

#[cfg(windows)]
mod windows_config;
#[cfg(windows)]
mod windows_memory;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, Manager, State};

use service::Backend;

struct Shared {
    backend: Mutex<Backend>,
    analysis: Mutex<Arc<AtomicBool>>,
    watcher: Mutex<Arc<AtomicBool>>,
    /// The watcher's latest status, for an interface that loads after it was sent.
    status: Arc<Mutex<String>>,
    /// The live dashboard's latest message, for the same reason.
    live: Arc<Mutex<String>>,
}

type Handle<'a> = State<'a, Arc<Shared>>;

fn lock(shared: &Shared) -> std::sync::MutexGuard<'_, Backend> {
    shared.backend.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[tauri::command]
async fn analyze(shared: Handle<'_>, replay: String, map: Option<String>, offset: Option<i32>) -> Result<String, String> {
    // A newer request cancels a map search that is still running.
    let canceled = Arc::new(AtomicBool::new(false));
    let previous = std::mem::replace(&mut *shared.analysis.lock().unwrap_or_else(|p| p.into_inner()), Arc::clone(&canceled));
    previous.store(true, Ordering::Relaxed);
    let shared = Arc::clone(&shared);
    tauri::async_runtime::spawn_blocking(move || {
        lock(&shared).analyze(Path::new(&replay), map.as_deref().map(Path::new), offset, &canceled)
    })
    .await
    .map_err(|error| error.to_string())
}

#[tauri::command]
fn watch_status(shared: Handle<'_>) -> String {
    shared.status.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

#[tauri::command]
fn live_status(shared: Handle<'_>) -> String {
    shared.live.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

#[tauri::command]
fn calibration(shared: Handle<'_>, offset: Option<i32>) -> String {
    lock(&shared).calibration(offset)
}

#[tauri::command]
fn reset_calibration(shared: Handle<'_>, offset: Option<i32>) -> String {
    lock(&shared).reset_calibration(offset)
}

#[tauri::command]
fn settings(shared: Handle<'_>) -> String {
    lock(&shared).settings_json()
}

#[tauri::command]
fn update_settings(
    app: AppHandle,
    shared: Handle<'_>,
    enabled: bool,
    auto_apply: bool,
    folder: Option<String>,
    player: String,
) -> Result<String, String> {
    let saved = lock(&shared).update_settings(enabled, auto_apply, folder.as_deref().map(Path::new), &player)?;
    restart_watch(&app, &shared);
    Ok(saved)
}

/// Files passed on the command line, such as by "Open with".
#[tauri::command]
fn launch_paths() -> Vec<String> {
    std::env::args_os().skip(1).map(|path| PathBuf::from(path).display().to_string()).collect()
}

fn restart_watch(app: &AppHandle, shared: &Arc<Shared>) {
    let stop = Arc::new(AtomicBool::new(false));
    let previous = std::mem::replace(&mut *shared.watcher.lock().unwrap_or_else(|p| p.into_inner()), Arc::clone(&stop));
    previous.store(true, Ordering::Relaxed);

    let (enabled, roots, player) = {
        let backend = lock(shared);
        (backend.settings.enabled, backend.watch_roots(), backend.settings.player.clone())
    };
    let status = Arc::clone(&shared.status);
    let publish = move |app: &AppHandle, json: String| {
        *status.lock().unwrap_or_else(|p| p.into_inner()) = json.clone();
        let _ = app.emit("watch", json);
    };
    if !enabled {
        publish(app, String::from(r#"{"type":"paused"}"#));
        return;
    }
    publish(app, String::from(r#"{"type":"searching"}"#));
    let app = app.clone();
    let shared = Arc::clone(shared);
    std::thread::spawn(move || {
        watch::run(&roots, &player, &stop, |event| match event {
            watch::Event::Replay { path, ticks } => {
                let result = lock(&shared).analyze_detected(&path, ticks, &stop);
                if !stop.load(Ordering::Relaxed) {
                    let message = json::Object::new()
                        .string("path", &path.display().to_string())
                        .integer("ticks", ticks as i64)
                        .raw("result", &result)
                        .finish();
                    let _ = app.emit("detected-play", message);
                }
            }
            other => publish(&app, service::watch_json(&other)),
        });
    });
}

#[cfg(windows)]
fn start_auto_apply(app: AppHandle, shared: Arc<Shared>) {
    std::thread::spawn(move || {
        let mut idle = false;
        let mut last_status = String::new();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(750));
            let pending = lock(&shared).has_queued_offset();
            let closed = pending && matches!(windows_config::osu_running(), Ok(false));
            let mut backend = lock(&shared);
            if idle && closed {
                backend.apply_queued(windows_config::replace);
            }
            idle = closed;
            let status = backend.auto_status();
            drop(backend);
            if status != last_status {
                last_status = status;
                let _ = app.emit("auto-apply-status", ());
            }
        }
    });
}

/// Reads osu!stable's memory for the live dashboard. `live::Session` does the
/// work; this loop only attaches to the game process and paces the polls.
#[cfg(windows)]
fn start_live(app: AppHandle, shared: Arc<Shared>) {
    use std::time::Duration;
    let live = Arc::clone(&shared.live);
    let events = app.clone();
    let publish = move |json: String| {
        *live.lock().unwrap_or_else(|p| p.into_inner()) = json.clone();
        let _ = events.emit("live", json);
    };
    std::thread::spawn(move || loop {
        let Some(mut process) = windows_memory::find_osu().and_then(windows_memory::Process::open) else {
            publish(live::not_running_json());
            std::thread::sleep(Duration::from_secs(2));
            continue;
        };
        // The running game shows where osu!stable is installed.
        if let Some(executable) = process.executable() {
            if lock(&shared).set_detected(&executable) {
                restart_watch(&app, &shared);
                let _ = app.emit("settings-changed", ());
            }
        }
        let mut session = live::Session::default();
        while process.running() {
            let mut changed = session.poll(&mut process);
            // Live pp needs the map's .osu file, found through osu!.db.
            if let Some(md5) = session.wanted_map() {
                let text = lock(&shared).map_text(&md5);
                session.provide_map(&md5, text.as_deref());
                changed = session.poll(&mut process).or(changed);
            }
            if let Some(json) = changed {
                publish(json);
            }
            std::thread::sleep(if session.ready() { Duration::from_millis(50) } else { Duration::from_secs(5) });
        }
    });
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let shared = Arc::new(Shared {
                backend: Mutex::new(Backend::load()),
                analysis: Mutex::new(Arc::new(AtomicBool::new(false))),
                watcher: Mutex::new(Arc::new(AtomicBool::new(false))),
                status: Arc::new(Mutex::new(String::from(r#"{"type":"searching"}"#))),
                live: Arc::new(Mutex::new(live::not_running_json())),
            });
            app.manage(Arc::clone(&shared));
            restart_watch(app.handle(), &shared);
            #[cfg(windows)]
            start_live(app.handle().clone(), Arc::clone(&shared));
            #[cfg(windows)]
            start_auto_apply(app.handle().clone(), shared);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            analyze,
            calibration,
            reset_calibration,
            settings,
            update_settings,
            watch_status,
            live_status,
            launch_paths
        ])
        .run(tauri::generate_context!())
        .expect("running osu! Timing");
}
