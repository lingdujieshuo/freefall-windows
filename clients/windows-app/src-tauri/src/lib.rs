//! Freefall for Windows: a tray app around the Freefall brain and the shared
//! Rust client core.
//!
//! - `brain`: starts the Python brain on loopback with an owner token.
//! - `agent`: runs one task at a time through the core session.
//! - `voice`: push to talk from the default microphone.
//! - `platform`: Windows backends (capture, UI Automation, input, hooks).
//! - `settings` / `secrets`: settings JSON and keys in Credential Manager.

pub mod agent;
pub mod brain;
pub mod locmodel;
pub mod owner;
pub mod platform;
pub mod secrets;
pub mod settings;
pub mod speech;
pub mod voice;

use std::collections::HashMap;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use freefall_client_core::protocol::Mode;
use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::agent::{Agent, OverlayShape, Request, TaskOptions, UiEvent};
use crate::secrets::Secrets;
use crate::settings::Settings;

/// `client` in session.create. The brain plans Windows keys for it.
pub const CLIENT_NAME: &str = freefall_windows::CLIENT_NAME;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum BrainStatus {
    Starting,
    Ready,
    Failed,
    Stopped,
}

#[derive(Serialize, Clone, Debug)]
pub struct BrainInfo {
    pub status: BrainStatus,
    pub error: Option<String>,
    pub notes: Vec<String>,
    pub python: Option<String>,
}

struct BrainSlot {
    brain: Option<brain::Brain>,
    info: BrainInfo,
    /// Bumped on every (re)start, so a slow start never replaces a newer one.
    generation: u64,
}

pub struct AppState {
    settings: Mutex<Settings>,
    secrets: Secrets,
    brain: Mutex<BrainSlot>,
    agent: Agent,
    recorder: Mutex<Option<voice::Recorder>>,
    current_task: AtomicU64,
    config_dir: PathBuf,
    data_dir: PathBuf,
    resource_dir: Option<PathBuf>,
    shortcuts: Mutex<(Option<Shortcut>, Option<Shortcut>)>,
    /// The mode and shared app picked in the panel, for the talk shortcut.
    choice: Mutex<(Option<String>, Option<String>)>,
    /// A speech model download in progress (the brain's Python).
    speech_child: Mutex<Option<std::process::Child>>,
}

#[derive(Serialize)]
struct VendorView {
    id: &'static str,
    env: &'static str,
    default_model: &'static str,
    base_url: Option<&'static str>,
}

#[derive(Serialize)]
struct StateView {
    settings: Settings,
    keys: HashMap<String, bool>,
    vendors: Vec<VendorView>,
    brain: BrainInfo,
    busy: bool,
    version: &'static str,
}

fn state_view(st: &AppState) -> StateView {
    let settings = st.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let keys = settings::KEY_ENVS
        .iter()
        .map(|k| (k.to_string(), st.secrets.has(k)))
        .collect();
    let vendors = settings::VENDORS
        .iter()
        .map(|v| VendorView {
            id: v.id,
            env: v.env,
            default_model: v.default_model,
            base_url: v.base_url,
        })
        .collect();
    let brain = st.brain.lock().map(|b| b.info.clone()).unwrap_or(BrainInfo {
        status: BrainStatus::Failed,
        error: Some("brain lock".into()),
        notes: vec![],
        python: None,
    });
    StateView {
        settings,
        keys,
        vendors,
        brain,
        busy: st.agent.busy(),
        version: env!("CARGO_PKG_VERSION"),
    }
}

fn emit_brain(app: &AppHandle) {
    let st = app.state::<AppState>();
    let info = st.brain.lock().map(|b| b.info.clone());
    if let Ok(info) = info {
        let _ = app.emit("brain", info);
    }
}

/// (Re)start the brain on a background thread with the current settings.
fn restart_brain(app: &AppHandle) {
    let st = app.state::<AppState>();
    let generation = {
        let Ok(mut slot) = st.brain.lock() else { return };
        slot.generation += 1;
        slot.brain = None; // dropping it stops the old brain
        slot.info = BrainInfo {
            status: BrainStatus::Starting,
            error: None,
            notes: vec![],
            python: None,
        };
        slot.generation
    };
    emit_brain(app);
    let app = app.clone();
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        let settings = st.settings.lock().map(|s| s.clone()).unwrap_or_default();
        let result = brain::start(&settings, &st.secrets, st.resource_dir.as_deref(), &st.data_dir);
        if let Ok(mut slot) = st.brain.lock() {
            if slot.generation != generation {
                return; // a newer start replaced this one; dropping `result` stops it
            }
            match result {
                Ok(b) => {
                    slot.info = BrainInfo {
                        status: BrainStatus::Ready,
                        error: None,
                        notes: b.notes(),
                        python: Some(b.python.display().to_string()),
                    };
                    slot.brain = Some(b);
                }
                Err(e) => {
                    slot.info = BrainInfo {
                        status: BrainStatus::Failed,
                        error: Some(e),
                        notes: vec![],
                        python: None,
                    };
                }
            }
        }
        emit_brain(&app);
        // Notes can arrive a moment after the brain listens.
        std::thread::sleep(Duration::from_secs(2));
        if let Ok(mut slot) = st.brain.lock()
            && slot.generation == generation
            && let Some(b) = slot.brain.as_ref()
        {
            slot.info.notes = b.notes();
        }
        emit_brain(&app);
    });
}

fn parse_mode(s: &str) -> Mode {
    Mode::parse(s).unwrap_or(Mode::DryRun)
}

fn task_options(st: &AppState, mode: Option<String>, private: Option<String>) -> Result<TaskOptions, String> {
    let settings = st.settings.lock().map_err(|_| "settings lock")?.clone();
    // Freefall plans from screenshots: a LocModel model that cannot see
    // images would only guess. Say so before anything runs.
    if settings.vendor == "locmodel"
        && let Some((_, url)) = settings.base_url_for_vendor()
        && locmodel::vision(&url) == Some(false)
    {
        return Err("LocModel 里正在运行的模型不能看图，Freefall 要靠截图规划。请在 LocModel 里换一个带“看图”标签的模型（例如 Qwen3.6、Gemma 4，需带看图组件 mmproj），再试。".into());
    }
    let mut slot = st.brain.lock().map_err(|_| "brain lock")?;
    if let Some(b) = slot.brain.as_mut()
        && let Some(why) = b.exited()
    {
        slot.brain = None;
        slot.info.status = BrainStatus::Failed;
        slot.info.error = Some(why);
    }
    let b = slot.brain.as_ref().ok_or_else(|| match slot.info.status {
        BrainStatus::Starting => "大脑还在启动，请稍等几秒".to_string(),
        _ => format!(
            "大脑没有运行：{}",
            slot.info.error.clone().unwrap_or_else(|| "在设置里保存一次可重新启动".into())
        ),
    })?;
    let mode = parse_mode(mode.as_deref().unwrap_or(&settings.mode));
    let private = private.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
    Ok(TaskOptions {
        brain_url: b.url.clone(),
        owner_token: Some(b.token.clone()),
        mode,
        private,
        drive_consent: settings.drive_accepted,
        seconds: settings.task_seconds,
    })
}

// ---- commands -------------------------------------------------------------

#[tauri::command]
fn get_state(st: tauri::State<'_, AppState>) -> StateView {
    state_view(&st)
}

#[derive(Deserialize)]
struct SavePayload {
    settings: Settings,
    /// env name -> new key; an empty string deletes it; absent: unchanged.
    #[serde(default)]
    keys: HashMap<String, String>,
}

#[tauri::command]
fn save_settings(app: AppHandle, st: tauri::State<'_, AppState>, payload: SavePayload) -> Result<StateView, String> {
    let s = payload.settings.normalized();
    s.save(&st.config_dir)?;
    let mut memory_only = Vec::new();
    for (name, value) in payload.keys {
        if !settings::KEY_ENVS.contains(&name.as_str()) {
            return Err(format!("unknown key {name}"));
        }
        if !st.secrets.set(&name, &value)? {
            memory_only.push(name);
        }
    }
    let capture_result = apply_capture_settings(&app, &s);
    apply_appearance(&app, &s);
    *st.settings.lock().map_err(|_| "settings lock")? = s;
    register_shortcuts(&app);
    restart_brain(&app);
    capture_result?;
    if !memory_only.is_empty() {
        let _ = app.emit(
            "toast",
            format!("凭据管理器拒绝保存 {}，本次运行有效", memory_only.join(", ")),
        );
    }
    Ok(state_view(&st))
}

/// The mode and the Drive consent change without restarting the brain.
#[tauri::command]
fn save_prefs(st: tauri::State<'_, AppState>, mode: Option<String>, drive_accepted: Option<bool>) -> Result<(), String> {
    let mut s = st.settings.lock().map_err(|_| "settings lock")?;
    let mut next = s.clone();
    if let Some(a) = drive_accepted {
        next.drive_accepted = a;
    }
    if let Some(m) = mode {
        next.mode = m;
    }
    let next = next.normalized();
    next.save(&st.config_dir)?;
    *s = next;
    Ok(())
}

#[tauri::command]
fn restart_brain_cmd(app: AppHandle) {
    restart_brain(&app);
}

#[tauri::command]
fn brain_log(st: tauri::State<'_, AppState>) -> Vec<String> {
    st.brain
        .lock()
        .ok()
        .and_then(|b| b.brain.as_ref().map(|b| b.lines()))
        .unwrap_or_default()
}

#[tauri::command]
fn speech_models() -> Vec<speech::ModelView> {
    speech::list()
}

#[derive(Serialize, Clone)]
struct SpeechProgress {
    spec: String,
    progress: f64,
    done: bool,
    error: Option<String>,
}

/// Download an on-device speech model with the brain's own installer (every
/// file hash-checked). Progress arrives as `speech-progress` events.
#[tauri::command]
fn speech_install(
    app: AppHandle,
    st: tauri::State<'_, AppState>,
    spec: String,
    mirror: Option<bool>,
) -> Result<(), String> {
    if st.speech_child.lock().map_err(|_| "lock")?.is_some() {
        return Err("已经在下载语音模型了".into());
    }
    let mirror = mirror.unwrap_or_else(|| st.settings.lock().map(|s| s.speech_mirror).unwrap_or(false));
    let (python, bundled) = brain::find_python(st.resource_dir.as_deref());
    std::thread::spawn(move || {
        let st = app.state::<AppState>();
        let send = |progress: f64, done: bool, error: Option<String>| {
            let _ = app.emit(
                "speech-progress",
                SpeechProgress {
                    spec: spec.clone(),
                    progress,
                    done,
                    error,
                },
            );
        };
        send(0.0, false, None);
        let result = speech::install(
            &python,
            bundled,
            &spec,
            mirror,
            |line| {
                if let speech::InstallLine::Progress(p) = line {
                    send(p, false, None);
                }
            },
            &st.speech_child,
        );
        match result {
            Ok(()) => {
                send(1.0, true, None);
                // "auto" speech-to-text picks the new model at the next start.
                restart_brain(&app);
            }
            Err(e) => send(0.0, true, Some(e)),
        }
    });
    Ok(())
}

#[tauri::command]
fn speech_cancel(st: tauri::State<'_, AppState>) {
    if let Ok(mut c) = st.speech_child.lock()
        && let Some(child) = c.as_mut()
    {
        let _ = child.kill();
    }
}

/// LocModel engines answering on this computer now.
#[tauri::command]
async fn detect_locmodel() -> Vec<locmodel::Found> {
    tauri::async_runtime::spawn_blocking(locmodel::detect)
        .await
        .unwrap_or_default()
}

/// Open one of our own web pages in the default browser.
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    const ALLOWED: &[&str] = &["https://locmodel.com", "https://github.com/lingdujieshuo/freefall-windows"];
    if !ALLOWED.contains(&url.as_str()) {
        return Err("not an allowed address".into());
    }
    #[cfg(windows)]
    let r = std::process::Command::new("explorer").arg(&url).spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(&url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(&url).spawn();
    r.map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_apps() -> Vec<platform::RunningApp> {
    platform::running_apps()
}

#[tauri::command]
fn run_text(
    st: tauri::State<'_, AppState>,
    text: String,
    mode: Option<String>,
    private: Option<String>,
) -> Result<u64, String> {
    let text = text.trim().to_string();
    if text.is_empty() {
        return Err("先输入要做的事".into());
    }
    let opts = task_options(&st, mode, private)?;
    let id = st.agent.submit(Request::Text(text), opts)?;
    st.current_task.store(id, Ordering::SeqCst);
    Ok(id)
}

#[tauri::command]
fn talk_start(st: tauri::State<'_, AppState>, mode: Option<String>, private: Option<String>) -> Result<u64, String> {
    start_talking(&st, mode, private)
}

fn start_talking(st: &AppState, mode: Option<String>, private: Option<String>) -> Result<u64, String> {
    let mut rec = st.recorder.lock().map_err(|_| "mic lock")?;
    if rec.is_some() {
        return Err("正在录音".into());
    }
    let opts = task_options(st, mode, private)?;
    let (tx, rx) = std::sync::mpsc::channel();
    let recorder = voice::Recorder::start(tx)?;
    let id = match st.agent.submit(Request::Voice(rx), opts) {
        Ok(id) => id,
        Err(e) => {
            recorder.stop();
            return Err(e);
        }
    };
    *rec = Some(recorder);
    st.current_task.store(id, Ordering::SeqCst);
    Ok(id)
}

#[tauri::command]
fn talk_stop(st: tauri::State<'_, AppState>) {
    stop_talking(&st);
}

fn stop_talking(st: &AppState) {
    if let Ok(mut rec) = st.recorder.lock()
        && let Some(r) = rec.take()
    {
        r.stop(); // closes the stream: the agent sends input.audio.end
    }
}

#[tauri::command]
fn stop_task(st: tauri::State<'_, AppState>) {
    st.agent.stop();
    stop_talking(&st);
}

#[tauri::command]
fn answer_confirm(st: tauri::State<'_, AppState>, confirm_id: String, choice: agent::Approval) {
    st.agent.answer(confirm_id, choice);
}

#[tauri::command]
fn set_choice(st: tauri::State<'_, AppState>, mode: Option<String>, private: Option<String>) {
    if let Ok(mut c) = st.choice.lock() {
        *c = (mode, private);
    }
}

#[tauri::command]
fn hide_panel(app: AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
}

// ---- windows, overlay, shortcuts, tray -------------------------------------

fn toggle_panel(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) {
            let _ = w.hide();
        } else {
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
        }
    }
}

/// Display affinity belongs to the native window and affects both OBS and
/// the model's full-screen capture. Reapply on save as well as at startup.
fn apply_capture_settings(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let mut errors = Vec::new();
    for (label, hide) in [
        ("confirm", true),
        ("main", settings.hide_from_capture),
        ("overlay", !settings.record_overlay),
    ] {
        let result = app.get_webview_window(label)
            .ok_or_else(|| format!("找不到窗口 {label}"))
            .and_then(|w| hide_from_capture(&w, hide));
        if let Err(e) = result {
            errors.push(format!("{label} ({e})"));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(format!("Windows 未能应用以下窗口的录屏设置，请检查录屏预览：{}", errors.join(", ")))
    }
}

fn hide_from_capture(w: &WebviewWindow, hide: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        let h = w.hwnd().map_err(|e| e.to_string())?;
        platform::exclude_from_capture(h.0 as isize, hide)
    }
    #[cfg(not(windows))]
    {
        let _ = w;
        platform::exclude_from_capture(0, hide)
    }
}

/// Show a window without taking the focus (Windows); elsewhere a plain show.
fn show_quietly(w: &WebviewWindow) {
    #[cfg(windows)]
    if let Ok(h) = w.hwnd() {
        platform::show_no_activate(h.0 as isize);
        return;
    }
    let _ = w.show();
}

/// Hide a window shown with `show_quietly`.
fn hide_quietly(w: &WebviewWindow) {
    #[cfg(windows)]
    if let Ok(h) = w.hwnd() {
        platform::hide_window(h.0 as isize);
        return;
    }
    let _ = w.hide();
}

fn confirm_title(language: &str) -> &'static str {
    match language {
        "en" => "Freefall approval",
        "zh-TW" => "Freefall 確認",
        _ => "Freefall 确认",
    }
}

/// The confirmation window: never focused, so a click on it leaves the
/// keyboard focus where the agent works.
fn create_confirm(app: &AppHandle, language: &str) -> tauri::Result<WebviewWindow> {
    let w = WebviewWindowBuilder::new(app, "confirm", WebviewUrl::App("confirm.html".into()))
        .title(confirm_title(language))
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .focusable(false)
        .resizable(false)
        .inner_size(450.0, 304.0)
        .visible(false)
        .build()?;
    Ok(w)
}

/// Bottom right of the primary display, above the taskbar.
fn place_confirm(w: &WebviewWindow) {
    if let Ok(Some(m)) = w.primary_monitor() {
        let scale = m.scale_factor();
        let (mw, mh) = (m.size().width as f64, m.size().height as f64);
        let (x, y) = (
            m.position().x as f64 + mw - (450.0 + 24.0) * scale,
            m.position().y as f64 + mh - (304.0 + 72.0) * scale,
        );
        let _ = w.set_position(tauri::PhysicalPosition::new(x as i32, y as i32));
    }
}

/// A click-through, transparent window over the primary display that shows
/// where Freefall is about to act. Hidden from capture by default.
fn create_overlay(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let w = WebviewWindowBuilder::new(app, "overlay", WebviewUrl::App("overlay.html".into()))
        .title("Freefall overlay")
        .transparent(true)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .resizable(false)
        .shadow(false)
        .visible(false)
        .build()?;
    // GTK (development on Linux) can only do this once the window is shown;
    // `on_agent_event` sets it again on every show.
    #[cfg(windows)]
    let _ = w.set_ignore_cursor_events(true);
    fit_overlay(&w);
    Ok(w)
}

/// Cover the primary monitor (display 1, the one full-screen capture shares).
fn fit_overlay(w: &WebviewWindow) {
    if let Ok(Some(m)) = w.primary_monitor() {
        let _ = w.set_position(*m.position());
        let _ = w.set_size(*m.size());
    }
}

#[derive(Serialize, Clone)]
struct OverlayCss {
    shape: OverlayShape,
}

/// Global physical pixels to the overlay's CSS pixels.
fn to_css(shape: OverlayShape, origin: (f64, f64), scale: f64) -> OverlayShape {
    let s = if scale > 0.0 { scale } else { 1.0 };
    let px = |x: f64| (x - origin.0) / s;
    let py = |y: f64| (y - origin.1) / s;
    match shape {
        OverlayShape::Point { x, y, line } => OverlayShape::Point { x: px(x), y: py(y), line },
        OverlayShape::Circle { x, y, r } => OverlayShape::Circle { x: px(x), y: py(y), r: r / s },
        OverlayShape::Arrow { x1, y1, x2, y2 } => OverlayShape::Arrow {
            x1: px(x1),
            y1: py(y1),
            x2: px(x2),
            y2: py(y2),
        },
        OverlayShape::Highlight { x, y, w, h } => OverlayShape::Highlight {
            x: px(x),
            y: py(y),
            w: w / s,
            h: h / s,
        },
        OverlayShape::Clear => OverlayShape::Clear,
    }
}

fn on_agent_event(app: &AppHandle, ev: UiEvent) {
    if matches!(ev, UiEvent::Finished { .. }) {
        stop_talking(&app.state::<AppState>());
    }
    let _ = app.emit_to("main", "agent", ev.clone());
    let show_overlay = app
        .state::<AppState>()
        .settings
        .lock()
        .map(|s| s.overlay)
        .unwrap_or(true);
    // Confirmations go to a small window that never takes the focus: the
    // agent's next key must still reach the app it works in.
    match &ev {
        UiEvent::Confirm { .. } => {
            if let Some(c) = app.get_webview_window("confirm") {
                place_confirm(&c);
                let _ = app.emit_to("confirm", "confirm-show", ev.clone());
                show_quietly(&c);
            }
        }
        UiEvent::ConfirmClosed { .. } | UiEvent::Finished { .. } => {
            if let Some(c) = app.get_webview_window("confirm") {
                hide_quietly(&c);
            }
        }
        _ => {}
    }
    // Drive mode: a click on Send gave the panel the focus. Hand it back to
    // the app the user was in; the panel stays open behind it.
    // Keep pointer capture on the microphone button until the user releases it.
    if (matches!(&ev, UiEvent::Started { mode, voice: false, .. } if mode == "drive")
        || matches!(&ev, UiEvent::VoiceEnded { mode, .. } if mode == "drive"))
        && app
            .get_webview_window("main")
            .is_some_and(|m| m.is_focused().unwrap_or(false))
    {
        platform::restore_foreground();
    }
    let Some(overlay) = app.get_webview_window("overlay") else { return };
    match &ev {
        UiEvent::Started { .. } if show_overlay => {
            fit_overlay(&overlay);
            show_quietly(&overlay);
            let _ = overlay.set_ignore_cursor_events(true);
            let _ = app.emit_to("overlay", "overlay-reset", ());
        }
        UiEvent::Overlay { shape, .. } => {
            let (origin, scale) = match overlay.primary_monitor() {
                Ok(Some(m)) => ((m.position().x as f64, m.position().y as f64), m.scale_factor()),
                _ => ((0.0, 0.0), 1.0),
            };
            let css = to_css(shape.clone(), origin, scale);
            let _ = app.emit_to("overlay", "overlay-shape", OverlayCss { shape: css });
        }
        UiEvent::Label { .. } | UiEvent::Say { .. } | UiEvent::Confirm { .. } => {
            let _ = app.emit_to("overlay", "overlay-status", ev.clone());
        }
        UiEvent::Finished { id, .. } => {
            let _ = app.emit_to("overlay", "overlay-status", ev.clone());
            let (app, id) = (app.clone(), *id);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(4));
                let st = app.state::<AppState>();
                if st.current_task.load(Ordering::SeqCst) == id
                    && !st.agent.busy()
                    && let Some(o) = app.get_webview_window("overlay")
                {
                    hide_quietly(&o);
                }
            });
        }
        _ => {}
    }
}

fn register_shortcuts(app: &AppHandle) {
    let st = app.state::<AppState>();
    let s = st.settings.lock().map(|s| s.clone()).unwrap_or_default();
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut errors = Vec::new();
    let mut parse = |text: &str, what: &str| -> Option<Shortcut> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        match Shortcut::from_str(text) {
            Ok(sc) => match gs.register(sc) {
                Ok(()) => Some(sc),
                Err(e) => {
                    errors.push(format!("{what} {text} 注册失败（可能被其他软件占用）: {e}"));
                    None
                }
            },
            Err(e) => {
                errors.push(format!("{what} {text} 格式不对: {e}"));
                None
            }
        }
    };
    let talk = parse(&s.talk_shortcut, "按住说话快捷键");
    let panel = parse(&s.panel_shortcut, "面板快捷键");
    if let Ok(mut slot) = st.shortcuts.lock() {
        *slot = (talk, panel);
    }
    for e in errors {
        let _ = app.emit("toast", e);
    }
}

fn on_shortcut(app: &AppHandle, shortcut: &Shortcut, pressed: bool) {
    let st = app.state::<AppState>();
    let (talk, panel) = st.shortcuts.lock().map(|s| *s).unwrap_or((None, None));
    if Some(*shortcut) == panel && pressed {
        toggle_panel(app);
    } else if Some(*shortcut) == talk {
        if pressed {
            // The panel's current mode and shared app, as the UI last set them.
            let (mode, private) = st.choice.lock().map(|c| c.clone()).unwrap_or((None, None));
            match start_talking(&st, mode, private) {
                Ok(_) => {
                    let _ = app.emit_to("main", "talk-shortcut", true);
                }
                Err(e) => {
                    let _ = app.emit("toast", e);
                }
            }
        } else {
            stop_talking(&st);
            let _ = app.emit_to("main", "talk-shortcut", false);
        }
    }
}

fn tray_menu(app: &AppHandle, language: &str) -> tauri::Result<Menu<tauri::Wry>> {
    let labels = match language {
        "en" => ["Show panel", "Stop task", "Restart engine", "Quit Freefall"],
        "zh-TW" => ["顯示面板", "停止目前的任務", "重新啟動引擎", "結束 Freefall"],
        _ => ["显示面板", "停止当前任务", "重启大脑", "退出 Freefall"],
    };
    let show = MenuItem::with_id(app, "show", labels[0], true, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", labels[1], true, None::<&str>)?;
    let restart = MenuItem::with_id(app, "restart", labels[2], true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", labels[3], true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    Menu::with_items(app, &[&show, &stop, &restart, &sep, &quit])
}

#[tauri::command]
fn get_appearance(st: tauri::State<'_, AppState>) -> Result<(String, String), String> {
    let s = st.settings.lock().map_err(|_| "settings lock")?;
    Ok((s.language.clone(), s.theme.clone()))
}

fn native_theme(app: &AppHandle, theme: &str) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_theme(match theme {
            "light" => Some(tauri::Theme::Light),
            "dark" => Some(tauri::Theme::Dark),
            _ => None,
        });
    }
}

fn apply_appearance(app: &AppHandle, settings: &Settings) {
    native_theme(app, &settings.theme);
    if let Some(w) = app.get_webview_window("confirm") {
        let _ = w.set_title(confirm_title(&settings.language));
    }
    if let Some(tray) = app.tray_by_id("freefall")
        && let Ok(menu) = tray_menu(app, &settings.language)
    {
        let _ = tray.set_menu(Some(menu));
    }
    let _ = app.emit("appearance", (&settings.language, &settings.theme));
}

// Appearance changes never restart a running task or submit pending credentials.
#[tauri::command]
fn save_appearance(app: AppHandle, st: tauri::State<'_, AppState>, language: String, theme: String) -> Result<(), String> {
    let mut guard = st.settings.lock().map_err(|_| "settings lock")?;
    let mut next = guard.clone();
    next.language = language;
    next.theme = theme;
    let next = next.normalized();
    next.save(&st.config_dir)?;
    *guard = next.clone();
    drop(guard);
    apply_appearance(&app, &next);
    Ok(())
}

fn build_tray(app: &AppHandle, language: &str) -> tauri::Result<()> {
    let menu = tray_menu(app, language)?;
    let mut tray = TrayIconBuilder::with_id("freefall")
        .tooltip("Freefall")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "show" => toggle_panel(app),
            "stop" => {
                let st = app.state::<AppState>();
                st.agent.stop();
                stop_talking(&st);
            }
            "restart" => restart_brain(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                toggle_panel(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    on_shortcut(app, shortcut, event.state() == ShortcutState::Pressed)
                })
                .build(),
        )
        .setup(|app| {
            let handle = app.handle().clone();
            let config_dir = app.path().app_config_dir()?;
            let data_dir = app.path().app_data_dir()?;
            let resource_dir = app.path().resource_dir().ok();
            let settings = Settings::load(&config_dir);
            let emit_handle = handle.clone();
            let agent = Agent::spawn(
                Arc::new(move |ev| on_agent_event(&emit_handle, ev)),
                Arc::new(platform::prepare),
            );
            app.manage(AppState {
                settings: Mutex::new(settings.clone()),
                secrets: Secrets::new(),
                brain: Mutex::new(BrainSlot {
                    brain: None,
                    info: BrainInfo {
                        status: BrainStatus::Stopped,
                        error: None,
                        notes: vec![],
                        python: None,
                    },
                    generation: 0,
                }),
                agent,
                recorder: Mutex::new(None),
                current_task: AtomicU64::new(0),
                config_dir,
                data_dir,
                resource_dir,
                shortcuts: Mutex::new((None, None)),
                choice: Mutex::new((None, None)),
                speech_child: Mutex::new(None),
            });
            build_tray(&handle, &settings.language)?;
            native_theme(&handle, &settings.theme);
            create_overlay(&handle)?;
            create_confirm(&handle, &settings.language)?;
            if let Err(e) = apply_capture_settings(&handle, &settings) {
                eprintln!("{e}");
            }
            register_shortcuts(&handle);
            platform::track_foreground();
            restart_brain(&handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the panel hides it; the app stays in the tray.
            if window.label() == "main"
                && let WindowEvent::CloseRequested { api, .. } = event
            {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            get_appearance,
            save_appearance,
            save_settings,
            save_prefs,
            restart_brain_cmd,
            brain_log,
            list_apps,
            detect_locmodel,
            speech_models,
            speech_install,
            speech_cancel,
            open_url,
            run_text,
            talk_start,
            talk_stop,
            stop_task,
            answer_confirm,
            set_choice,
            hide_panel,
        ])
        .run(tauri::generate_context!())
        .expect("Freefall failed to start");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_points_become_css_pixels() {
        let p = to_css(
            OverlayShape::Point {
                x: 2020.0,
                y: 540.0,
                line: "click 1 1".into(),
            },
            (1920.0, 0.0),
            2.0,
        );
        assert_eq!(
            p,
            OverlayShape::Point {
                x: 50.0,
                y: 270.0,
                line: "click 1 1".into()
            }
        );
        let h = to_css(
            OverlayShape::Highlight {
                x: 0.0,
                y: 0.0,
                w: 300.0,
                h: 150.0,
            },
            (0.0, 0.0),
            1.5,
        );
        assert_eq!(
            h,
            OverlayShape::Highlight {
                x: 0.0,
                y: 0.0,
                w: 200.0,
                h: 100.0
            }
        );
    }
}
