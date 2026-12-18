//! Runs one task at a time on a worker thread: connect to the brain, share
//! the screen (or one app), send the request (typed or spoken), carry out the
//! brain's commands through the core's mode and safety rules, and report
//! everything to the UI as it happens.
//!
//! The session is the core's `Client`, the same one the command-line clients
//! use; this module only adds the UI: confirmations go to the user, pointer
//! targets and drawings go to the overlay, and the Stop button ends the run.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use freefall_client_core::backend::Backends;
use freefall_client_core::privacy::{CaptureScope, TargetBinding};
use freefall_client_core::protocol::{BrainEvent, Mode};
use freefall_client_core::session::{Client, ClientConfig, Overlay, UserMonitor};
use freefall_client_core::transport::{Transport, WsTransport};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Approval {
    Allow,
    Stepwise,
    Deny,
}

use crate::owner;

/// What the UI shows. Sent as the `agent` event.
#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UiEvent {
    /// A task started: what is shared and how to stop.
    Started { id: u64, mode: String, scope: String, voice: bool },
    VoiceEnded { id: u64, mode: String },
    /// The brain's status label (Thinking, Working, Listening...).
    Label { id: u64, label: String, detail: Option<String> },
    /// What the user said, once transcribed (the task title).
    Task { id: u64, state: String, title: String },
    /// A reply.
    Say { id: u64, text: String },
    /// One command and how it went.
    Command { id: u64, cmd_id: String, line: String, ok: bool, detail: String },
    /// A new, single-use choice for a task or one protected step.
    Confirm { id: u64, confirm_id: String, task: bool, summary: String, countdown_s: f64 },
    ConfirmClosed { id: u64, approved: bool },
    /// For the overlay, in global physical pixels.
    Overlay { id: u64, shape: OverlayShape },
    /// A note for the log (capture refusals, brain errors).
    Note { id: u64, text: String },
    /// The task ended.
    Finished { id: u64, ok: bool, reason: String },
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum OverlayShape {
    Point { x: f64, y: f64, line: String },
    Circle { x: f64, y: f64, r: f64 },
    Arrow { x1: f64, y1: f64, x2: f64, y2: f64 },
    Highlight { x: f64, y: f64, w: f64, h: f64 },
    Clear,
}

impl From<Overlay> for OverlayShape {
    fn from(o: Overlay) -> Self {
        match o {
            Overlay::Point { x, y, line, .. } => OverlayShape::Point { x, y, line },
            Overlay::Circle { x, y, r } => OverlayShape::Circle { x, y, r },
            Overlay::Arrow { x1, y1, x2, y2 } => OverlayShape::Arrow { x1, y1, x2, y2 },
            Overlay::Highlight { x, y, w, h } => OverlayShape::Highlight { x, y, w, h },
            Overlay::Clear => OverlayShape::Clear,
        }
    }
}

pub type Emit = Arc<dyn Fn(UiEvent) + Send + Sync>;

/// How one task runs.
#[derive(Debug, Clone)]
pub struct TaskOptions {
    pub brain_url: String,
    pub owner_token: Option<String>,
    pub mode: Mode,
    /// Private mode: the executable name of the one app to share.
    pub private: Option<String>,
    /// The user accepted Drive mode in Settings.
    pub drive_consent: bool,
    pub seconds: u64,
}

pub enum Request {
    Text(String),
    /// PCM16 24 kHz mono chunks; the channel closing ends the utterance.
    Voice(Receiver<Vec<u8>>),
}

struct Job {
    id: u64,
    request: Request,
    opts: TaskOptions,
}

/// The UI's handle on the worker.
pub struct Agent {
    jobs: Sender<Job>,
    stop: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
    confirms: Sender<(String, Approval)>,
    next_id: Mutex<u64>,
}

/// Makes the OS backends for one task (real ones on Windows, fakes elsewhere).
pub type BackendFactory = Arc<dyn Fn(&TaskOptions) -> Result<Prepared, String> + Send + Sync>;

/// Backends plus what Private mode binds and the OS input monitor.
pub struct Prepared {
    pub backends: Backends,
    pub binding: Option<TargetBinding>,
    pub display: u32,
    pub monitor: Option<UserMonitor>,
    pub open_notepad: Option<fn(&AtomicBool) -> Result<(), String>>,
    /// Keeps OS resources (hooks) alive for the task.
    pub keep: Option<Box<dyn std::any::Any>>,
}

impl Agent {
    pub fn spawn(emit: Emit, backends: BackendFactory) -> Agent {
        let (jobs_tx, jobs_rx) = channel::<Job>();
        let (confirm_tx, confirm_rx) = channel::<(String, Approval)>();
        let confirm_rx = Arc::new(Mutex::new(confirm_rx));
        let stop = Arc::new(AtomicBool::new(false));
        let busy = Arc::new(AtomicBool::new(false));
        let (s, b) = (stop.clone(), busy.clone());
        std::thread::Builder::new()
            .name("freefall-agent".into())
            .spawn(move || {
                for job in jobs_rx {
                    let id = job.id;
                    let result = run_task(job, &emit, &backends, &s, &confirm_rx);
                    let (ok, reason) = match result {
                        Ok(reason) => (true, reason),
                        Err(e) => (false, e),
                    };
                    emit(UiEvent::Finished { id, ok, reason });
                    b.store(false, Ordering::SeqCst);
                }
            })
            .expect("agent thread");
        Agent {
            jobs: jobs_tx,
            stop,
            busy,
            confirms: confirm_tx,
            next_id: Mutex::new(0),
        }
    }

    pub fn busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }

    /// Queue a task. Refused while one runs.
    pub fn submit(&self, request: Request, opts: TaskOptions) -> Result<u64, String> {
        if self.busy.swap(true, Ordering::SeqCst) {
            return Err("上一个任务还在进行，先停止它".into());
        }
        // Clear the last task's flag before publishing this job. Resetting
        // it on the worker can erase a Stop pressed right after submission.
        self.stop.store(false, Ordering::SeqCst);
        let id = {
            let mut n = self.next_id.lock().map_err(|_| "agent lock")?;
            *n += 1;
            *n
        };
        self.jobs.send(Job { id, request, opts }).map_err(|_| {
            self.busy.store(false, Ordering::SeqCst);
            "agent stopped".to_string()
        })?;
        Ok(id)
    }

    /// Stop the running task: commands not run yet never run, held keys are
    /// let go, and the session closes.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    pub fn answer(&self, confirm_id: String, approved: Approval) {
        let _ = self.confirms.send((confirm_id, approved));
    }
}

fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::DryRun => "dry-run",
        Mode::Guide => "guide",
        Mode::Background => "background",
        Mode::Drive => "drive",
    }
}

/// Match only a direct launch request, never model output or a filename.
fn notepad_request(text: &str) -> Option<&str> {
    fn strip<'a>(t: &'a str, prefixes: &[&str]) -> Option<&'a str> {
        prefixes.iter().find_map(|p| {
            t.get(..p.len()).filter(|s| s.eq_ignore_ascii_case(p)).map(|_| t[p.len()..].trim_start())
        })
    }
    let t = text.trim();
    let t = strip(t, &["请帮我", "麻烦帮我", "帮我", "请", "麻烦", "請幫我", "麻煩幫我", "幫我", "請", "麻煩", "先"]).unwrap_or(t);
    let t = strip(t, &["打开", "启动", "開啟", "打開", "啟動", "open "])?;
    let t = strip(t, &["windows"]).unwrap_or(t);
    let t = strip(t, &["系统自带的", "系统自带", "自带的", "系统", "自带", "系統內建的", "系統內建", "內建的", "系統", "內建"]).unwrap_or(t);
    let rest = strip(t, &["记事本", "記事本", "notepad.exe", "notepad"])?;
    if rest.trim_matches(['。', '.', '！', '!']).is_empty() {
        return Some("");
    }
    strip(rest, &["，", ",", "。", "并且", "并", "然后", "並且", "並", "然後", "and "])
}

fn run_task(
    job: Job,
    emit: &Emit,
    factory: &BackendFactory,
    stop: &Arc<AtomicBool>,
    confirms: &Arc<Mutex<Receiver<(String, Approval)>>>,
) -> Result<String, String> {
    let Job { id, request, opts } = job;
    if stop.load(Ordering::SeqCst) {
        return Ok("已停止".into());
    }
    if opts.mode == Mode::Background && opts.private.is_none() {
        return Err("后台模式只能操作一个应用：先在“共享范围”里选一个应用".into());
    }
    if opts.mode == Mode::Drive && !opts.drive_consent {
        return Err("接管模式需要先在设置里阅读并同意说明".into());
    }
    let mut prepared = factory(&opts)?;
    let mut cfg = ClientConfig::new(crate::CLIENT_NAME);
    cfg.mode = opts.mode;
    cfg.drive_consent = opts.drive_consent && opts.mode == Mode::Drive;
    cfg.owner = opts.owner_token.as_deref().map(owner::session_proof);
    let scope_text = match (&opts.private, prepared.binding) {
        (Some(name), Some(binding)) => {
            cfg.scope = CaptureScope::Private {
                display: prepared.display,
                binding,
                name: name.clone(),
            };
            format!("只共享 {name} 的窗口")
        }
        (Some(name), None) => return Err(format!("找不到正在运行的 {name}")),
        (None, _) => "共享整个主屏幕".to_string(),
    };
    let voice = matches!(request, Request::Voice(_));
    emit(UiEvent::Started {
        id,
        mode: mode_name(opts.mode).into(),
        scope: scope_text.clone(),
        voice,
    });

    let status = |label: &str| emit(UiEvent::Label { id, label: label.into(), detail: None });
    // Keep the utterance local until the user releases the talk button and
    // approves. No connection, frames or commands while the prompt is open.
    let mut arbiter = freefall_client_core::safety::InputArbiter::new();
    let mut cancelled = || {
        stop.load(Ordering::SeqCst) || prepared.monitor.as_mut().is_some_and(|read| {
            read().into_iter().any(|event| {
                arbiter.observe(event, false) == freefall_client_core::safety::Decision::KillAll
            })
        })
    };
    let budget = Duration::from_secs(opts.seconds);
    let mut audio = Vec::new();
    let mut text = match request {
        Request::Text(text) => Some(text),
        Request::Voice(rx) => {
            status("Recording");
            let recording = Instant::now();
            loop {
                if cancelled() {
                    return Ok("已停止".into());
                }
                if recording.elapsed() >= budget.min(Duration::from_secs(120)) || audio.len() > 120 * 48_000 {
                    return Err("录音超时，已取消。请按住说话，松开后发送。".into());
                }
                match rx.recv_timeout(Duration::from_millis(30)) {
                    Ok(pcm) => audio.extend_from_slice(&pcm),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
            emit(UiEvent::VoiceEnded { id, mode: mode_name(opts.mode).into() });
            None
        }
    };
    if cancelled() {
        return Ok("已停止".into());
    }
    let inbox = ConfirmInbox(confirms.clone());
    if matches!(opts.mode, Mode::Drive | Mode::Background) {
        let mode = if opts.mode == Mode::Drive { "接管" } else { "后台" };
        let instruction = text.as_deref().unwrap_or("刚刚录制的语音指令");
        let summary = format!("{mode} · {scope_text}\n{instruction}");
        let choice = inbox.ask(emit, id, true, summary, 60.0, &mut cancelled);
        if cancelled() {
            return Ok("已停止".into());
        }
        let stepwise = match choice {
            Approval::Allow if cfg.owner.is_some() => false,
            Approval::Allow | Approval::Stepwise => true,
            Approval::Deny => return Ok("本次任务未授权或已超时，未执行操作".into()),
        };
        // The authenticated brain still enforces hard denials and mandatory
        // close/quit checks. Never fabricate affirmative replies to those.
        cfg.confirmations = Some(stepwise);
        emit(UiEvent::Note {
            id,
            text: if stepwise { "本次任务逐步确认" } else { "已授权本次任务，结束后自动失效" }.into(),
        });
    }

    status("Connecting");
    let t = WsTransport::connect(&opts.brain_url, Duration::from_secs(5))?;
    let mut c = Client::new(cfg, t, prepared.backends);
    let _keep = prepared.keep;
    if let Some(m) = prepared.monitor {
        c.set_user_monitor(m);
    }
    {
        let emit = emit.clone();
        let stop = stop.clone();
        c.set_confirmer(Box::new(move |r| {
            inbox.ask(&emit, id, false, r.summary.clone(), r.countdown_s, || stop.load(Ordering::SeqCst))
                == Approval::Allow
        }));
    }
    {
        let emit = emit.clone();
        c.set_observer(Box::new(move |o| emit(UiEvent::Overlay { id, shape: o.into() })));
    }
    c.start(Duration::from_secs(10))?;
    c.poll_user()?;
    if stop.load(Ordering::SeqCst) || c.stopped() {
        return Ok("已停止".into());
    }
    let mut seen = Seen::default();
    if opts.mode == Mode::Drive && opts.private.is_none()
        && let (Some(open), Some(instruction)) = (prepared.open_notepad, text.as_deref())
        && let Some(rest) = notepad_request(instruction)
    {
        open(stop)?;
        c.poll_user()?;
        if stop.load(Ordering::SeqCst) || c.stopped() {
            return Ok("已停止".into());
        }
        emit(UiEvent::Note { id, text: "已打开并核对 Windows 记事本（notepad.exe）".into() });
        if rest.is_empty() {
            return Ok("已打开 Windows 记事本".into());
        }
        seen.acted = true;
        text = Some(format!("Windows 系统记事本（notepad.exe）已在前台。不要重新搜索或启动应用。接下来：{rest}"));
    }
    status("Capturing");
    if !c.capture_once()? {
        seen.flush(&mut c, id, emit);
        return Err("没有获取到首帧，请检查共享范围和目标窗口是否可见，再试一次。".into());
    }
    seen.flush(&mut c, id, emit);
    if stop.load(Ordering::SeqCst) {
        return Ok("已停止".into());
    }

    let started = Instant::now();
    let mut last_frame = Instant::now();
    if let Some(text) = text {
        c.send_text(&text)?;
        status("Submitted");
    } else {
        for pcm in audio.chunks(4800) {
            if stop.load(Ordering::SeqCst) {
                return Ok("已停止".into());
            }
            c.send_audio(pcm)?;
        }
        status("Transcribing");
        c.end_audio()?;
    }

    // Answer the brain until the task ends.
    let submitted = Instant::now();
    let mut quiet_since = Instant::now();
    let mut told_slow = false;
    let outcome = loop {
        if stop.load(Ordering::SeqCst) {
            break Ok("已停止".to_string());
        }
        if started.elapsed() >= budget {
            break Err(format!("超过 {} 秒，任务已结束", opts.seconds));
        }
        if !voice && !seen.task_active && submitted.elapsed() >= Duration::from_secs(15) {
            break Err("大脑在 15 秒内没有接收任务。请点击右上角状态，查看日志并重启大脑。".into());
        }
        c.poll_user()?;
        if c.stopped() {
            break Ok("你按了两次 Esc，已全部停止".to_string());
        }
        let event = c.pump(Duration::from_millis(100))?;
        if event.is_some() {
            quiet_since = Instant::now();
        } else if !told_slow && quiet_since.elapsed() >= Duration::from_secs(20) {
            told_slow = true;
            emit(UiEvent::Note {
                id,
                text: "模型 20 秒没有回应：本机大模型看一张截图可能要几十秒，请稍等；一直没反应就点右上角“就绪”看大脑日志。".into(),
            });
        }
        let end = seen.event(event.as_ref(), id, emit);
        seen.flush(&mut c, id, emit);
        if c.stopped() {
            break Ok("你按了两次 Esc，已全部停止".to_string());
        }
        if let Some(Ok(_)) = &end
            && opts.mode == Mode::Drive
            && !seen.acted
        {
            break Ok("本次未执行鼠标、键盘或控件操作".into());
        }
        if let Some(end) = end {
            break end;
        }
        if last_frame.elapsed() >= Duration::from_secs(1) {
            c.capture_once()?;
            last_frame = Instant::now();
        }
    };
    let released = c.release_input();
    if !released.is_empty() {
        emit(UiEvent::Note {
            id,
            text: format!("已松开: {}", released.join(", ")),
        });
    }
    for hint in c.refusal_hints().collect::<Vec<_>>() {
        emit(UiEvent::Note { id, text: hint });
    }
    seen.flush(&mut c, id, emit);
    outcome
}

/// Answers from the UI, read on the worker thread while the session asks.
struct ConfirmInbox(Arc<Mutex<Receiver<(String, Approval)>>>);

impl ConfirmInbox {
    fn ask(
        &self, emit: &Emit, id: u64, task: bool, summary: String, countdown_s: f64,
        mut cancelled: impl FnMut() -> bool,
    ) -> Approval {
        if cancelled() || !countdown_s.is_finite() || countdown_s <= 0.0 {
            return Approval::Deny;
        }
        let Ok(rx) = self.0.lock() else { return Approval::Deny };
        while rx.try_recv().is_ok() {}
        let confirm_id = owner::new_token();
        let deadline = Instant::now() + Duration::from_secs_f64(countdown_s.min(120.0));
        emit(UiEvent::Confirm { id, confirm_id: confirm_id.clone(), task, summary, countdown_s });
        let mut answer = Approval::Deny;
        while !cancelled() && Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match rx.recv_timeout(remaining.min(Duration::from_millis(80))) {
                Ok((cid, choice)) if cid == confirm_id => {
                    if Instant::now() < deadline && !cancelled() && (task || choice != Approval::Stepwise) {
                        answer = choice;
                    }
                    break;
                }
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        emit(UiEvent::ConfirmClosed { id, approved: answer != Approval::Deny });
        answer
    }
}

/// What has been reported already, so each item goes to the UI once.
#[derive(Default)]
struct Seen {
    results: usize,
    said: usize,
    log: usize,
    task_active: bool,
    acted: bool,
    lines: std::collections::HashMap<String, String>,
}

impl Seen {
    /// Report one brain event. Some(outcome) when it ends the task.
    fn event(&mut self, event: Option<&BrainEvent>, id: u64, emit: &Emit) -> Option<Result<String, String>> {
        match event? {
            BrainEvent::Commands(batch) => {
                for cmd in &batch.cmds {
                    self.lines.insert(cmd.cmd_id.clone(), cmd.line.clone());
                }
                None
            }
            // The server queues Listening with session.created, before it
            // can receive a frame or the request. It is not task progress.
            BrainEvent::Label(l) if !self.task_active && l.label == "Listening" => None,
            BrainEvent::Label(l) => {
                emit(UiEvent::Label {
                    id,
                    label: l.label.clone(),
                    detail: l.detail.clone(),
                });
                None
            }
            BrainEvent::TaskUpdated(t) => {
                emit(UiEvent::Task {
                    id,
                    state: t.state.clone(),
                    title: t.title.clone(),
                });
                match t.state.as_str() {
                    "done" => Some(Ok("完成".into())),
                    "stopped" => Some(Err("任务被大脑停止".into())),
                    _ => {
                        self.task_active = true;
                        None
                    }
                }
            }
            // An error before any task started (no transcript, no key):
            // nothing will run, so the run ends with it.
            BrainEvent::Error(e) if !self.task_active => Some(Err(format!("{}: {}", e.code, e.message))),
            _ => None,
        }
    }

    fn flush<T: Transport>(&mut self, c: &mut Client<T>, id: u64, emit: &Emit) {
        for r in &c.results[self.results..] {
            let line = self.lines.get(&r.cmd_id).cloned().unwrap_or_else(|| r.cmd_id.clone());
            let detail = match (&r.error, &r.observed) {
                (Some(e), _) => e.clone(),
                (None, Some(o)) => o.get("via").and_then(|v| v.as_str()).unwrap_or("").to_string()
                    + &o.get("planned")
                        .map(|p| format!(" {p}"))
                        .unwrap_or_default(),
                (None, None) => String::new(),
            };
            if r.ok && (detail.starts_with("hid-events") || detail.starts_with("uia") || detail.starts_with("ax-")) {
                self.acted = true;
            }
            emit(UiEvent::Command {
                id,
                cmd_id: r.cmd_id.clone(),
                line,
                ok: r.ok,
                detail,
            });
        }
        self.results = c.results.len();
        for s in &c.said[self.said..] {
            emit(UiEvent::Say { id, text: s.clone() });
        }
        self.said = c.said.len();
        for l in &c.log[self.log..] {
            emit(UiEvent::Note { id, text: l.clone() });
        }
        self.log = c.log.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirmation_rejects_stale_replies_and_timeout() {
        let (tx, rx) = channel();
        let inbox = ConfirmInbox(Arc::new(Mutex::new(rx)));
        let emit: Emit = Arc::new(move |e| {
            if matches!(e, UiEvent::Confirm { .. }) {
                tx.send(("old".into(), Approval::Allow)).unwrap();
            }
        });
        assert_eq!(inbox.ask(&emit, 1, true, "test".into(), 0.02, || false), Approval::Deny);
        assert_eq!(inbox.ask(&emit, 2, true, "test".into(), 60.0, || true), Approval::Deny);
    }

    #[test]
    fn exact_notepad_intent() {
        for t in ["打开记事本", "请帮我打开 Windows 自带的记事本。", "启动Notepad.exe", "Open Notepad"] {
            assert_eq!(notepad_request(t), Some(""), "{t}");
        }
        assert_eq!(notepad_request("打开记事本，输入 Hello"), Some("输入 Hello"));
        assert_eq!(notepad_request("請幫我開啟 Windows 內建的記事本"), Some(""));
        assert_eq!(notepad_request("開啟記事本，撰寫一段週報開頭"), Some("撰寫一段週報開頭"));
        assert_eq!(notepad_request("打開 Notepad++"), None);
        for t in ["打开Notepad++", "打开 Notepad ++", "不要打开记事本", "打开记事本文件", "打开记事本++", "打开notepad.exe.bat", "输入打开记事本"] {
            assert_eq!(notepad_request(t), None, "{t}");
        }
    }
}
