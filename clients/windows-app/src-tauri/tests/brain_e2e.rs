//! The app's brain manager and agent against the real Python brain with the
//! scripted fake model (no key, loopback only) and the core's fake OS
//! backends. Runs when FREEFALL_PYTHON points at a Python with the brain
//! installed (`pip install -e .` at the repo root); skipped otherwise.

use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use freefall_client_core::protocol::Mode;
use freefall_desktop::agent::{Agent, Approval, Request, TaskOptions, UiEvent};
use freefall_desktop::brain;
use freefall_desktop::secrets::Secrets;
use freefall_desktop::settings::Settings;

// Even on Windows, the automated suite never shares the user's desktop or
// posts input. A real capture backend belongs in a separate opt-in smoke test.
fn fixture(_: &TaskOptions) -> Result<freefall_desktop::agent::Prepared, String> {
    Ok(freefall_desktop::agent::Prepared {
        backends: freefall_client_core::fakes::backends(None).0,
        binding: None,
        display: 1,
        open_notepad: None,
        monitor: None,
        keep: None,
    })
}

fn python() -> Option<String> {
    std::env::var("FREEFALL_PYTHON").ok().filter(|p| !p.is_empty())
}

fn wait_finished(agent: &Agent, events: &Arc<Mutex<Vec<UiEvent>>>, id: u64) -> Vec<UiEvent> {
    finish_with(agent, events, id, Approval::Allow)
}

fn finish_with(agent: &Agent, events: &Arc<Mutex<Vec<UiEvent>>>, id: u64, choice: Approval) -> Vec<UiEvent> {
    let deadline = Instant::now() + Duration::from_secs(60);
    let mut answered = std::collections::HashSet::new();
    while Instant::now() < deadline {
        let evs = events.lock().unwrap().clone();
        for event in &evs {
            if let UiEvent::Confirm { id: i, confirm_id, task, .. } = event
                && *i == id && answered.insert(confirm_id.clone())
            {
                agent.answer(confirm_id.clone(), if *task { choice } else { Approval::Deny });
            }
        }
        if evs
            .iter()
            .any(|e| matches!(e, UiEvent::Finished { id: i, .. } if *i == id))
        {
            return evs;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("task {id} did not finish: {:#?}", events.lock().unwrap());
}

fn finished(evs: &[UiEvent], id: u64) -> (bool, String) {
    evs.iter()
        .find_map(|e| match e {
            UiEvent::Finished { id: i, ok, reason } if *i == id => Some((*ok, reason.clone())),
            _ => None,
        })
        .unwrap()
}

#[test]
fn tasks_run_against_the_real_brain() {
    if python().is_none() {
        eprintln!("skipped: set FREEFALL_PYTHON");
        return;
    }
    let dir = std::env::temp_dir().join(format!("ff-app-e2e-{}", std::process::id()));
    let settings = Settings {
        vendor: "fake".into(),
        model: "demo".into(),
        ..Settings::default()
    };
    let mut b = brain::start(&settings, &Secrets::new(), None, &dir).expect("brain starts");
    assert!(b.url.starts_with("ws://127.0.0.1:"));
    let toml = std::fs::read_to_string(dir.join("brain.toml")).unwrap();
    assert!(toml.contains("provider = \"fake:demo\""), "{toml}");
    assert!(toml.contains("stt = \"fake:search\""), "{toml}");

    let events = Arc::new(Mutex::new(Vec::<UiEvent>::new()));
    let sink = events.clone();
    let agent = Agent::spawn(Arc::new(move |e| sink.lock().unwrap().push(e)), Arc::new(fixture));
    let opts = |mode: Mode| TaskOptions {
        brain_url: b.url.clone(),
        owner_token: Some(b.token.clone()),
        mode,
        private: None,
        drive_consent: true,
        seconds: 40,
    };

    // 1. A typed request in dry-run: planned, nothing posted.
    let id = agent.submit(Request::Text("hi".into()), opts(Mode::DryRun)).unwrap();
    assert!(
        agent.submit(Request::Text("again".into()), opts(Mode::DryRun)).is_err(),
        "one task at a time"
    );
    let evs = wait_finished(&agent, &events, id);
    let (ok, reason) = finished(&evs, id);
    assert!(ok, "dry run: {reason}\n{evs:#?}");
    assert!(
        evs.iter()
            .any(|e| matches!(e, UiEvent::Label { label, .. } if label == "Submitted"))
    );
    assert!(
        !evs.iter()
            .any(|e| matches!(e, UiEvent::Label { label, .. } if label == "Listening"))
    );
    assert!(
        evs.iter()
            .any(|e| matches!(e, UiEvent::Started { id: i, .. } if *i == id))
    );
    let cmds: Vec<_> = evs
        .iter()
        .filter_map(|e| match e {
            UiEvent::Command {
                id: i,
                line,
                ok,
                detail,
                ..
            } if *i == id => Some((line.clone(), *ok, detail.clone())),
            _ => None,
        })
        .collect();
    assert!(!cmds.is_empty(), "the demo plans commands: {evs:#?}");
    assert!(
        cmds.iter().all(|(line, _, _)| !line.starts_with("00")),
        "lines, not ids: {cmds:?}"
    );
    eprintln!("dry-run commands: {cmds:#?}");

    // 2. Drive, with the owner proof: the brain accepts the session (the
    // scripted model itself then stays in dry-run, a brain rule), while a
    // client without the proof is refused Drive outright.
    let id = agent.submit(Request::Text("hi".into()), opts(Mode::Drive)).unwrap();
    let evs = wait_finished(&agent, &events, id);
    let (ok, reason) = finished(&evs, id);
    assert!(
        !ok && reason.starts_with("dry_run_only"),
        "owner drive session: {reason}"
    );
    let mut stranger = opts(Mode::Drive);
    stranger.owner_token = None;
    let id = agent.submit(Request::Text("hi".into()), stranger).unwrap();
    let evs = wait_finished(&agent, &events, id);
    let (ok, reason) = finished(&evs, id);
    assert!(
        !ok && !reason.starts_with("dry_run_only"),
        "no proof, no session: {reason}"
    );
    eprintln!("stranger: {reason}");

    // 3. Push to talk: PCM goes up, the fake STT hears "search".
    let (tx, rx) = channel();
    let id = agent.submit(Request::Voice(rx), opts(Mode::DryRun)).unwrap();
    let tone: Vec<i16> = (0..24_000)
        .map(|i| (((i as f32) * 0.06).sin() * 12_000.0) as i16)
        .collect();
    for chunk in tone.chunks(2400) {
        tx.send(freefall_desktop::voice::to_bytes(chunk)).unwrap();
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(tx);
    let evs = wait_finished(&agent, &events, id);
    let voice: Vec<_> = evs
        .iter()
        .filter(|e| match e {
            UiEvent::Started { id: i, .. }
            | UiEvent::Task { id: i, .. }
            | UiEvent::Finished { id: i, .. }
            | UiEvent::Say { id: i, .. }
            | UiEvent::Note { id: i, .. } => *i == id,
            _ => false,
        })
        .cloned()
        .collect();
    eprintln!("voice: {voice:#?}");
    assert!(
        evs.iter()
            .any(|e| matches!(e, UiEvent::Task { id: i, title, .. } if *i == id && title.contains("search"))),
        "the transcript became the task: {voice:#?}"
    );

    // 4. Stop ends a running task.
    let id = agent.submit(Request::Text("hi".into()), opts(Mode::DryRun)).unwrap();
    agent.stop();
    let evs = wait_finished(&agent, &events, id);
    assert_eq!(finished(&evs, id), (true, "已停止".into()));

    assert!(b.exited().is_none(), "the brain is still up");
    drop(b);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A stand-in for LocModel's llama.cpp server: /v1/models and a streamed
/// chat completion that answers with one `done` line.
fn fake_locmodel(script_pending: Arc<std::sync::atomic::AtomicBool>) -> u16 {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for conn in l.incoming().flatten() {
            let script_pending = script_pending.clone();
            std::thread::spawn(move || {
                let mut c = conn;
                let mut buf = Vec::new();
                let mut chunk = [0u8; 65536];
                // Read the header and the declared body.
                loop {
                    let n = c.read(&mut chunk).unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(h) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&buf[..h]).to_ascii_lowercase();
                        let len = head
                            .lines()
                            .find_map(|l| {
                                l.strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if buf.len() >= h + 4 + len {
                            break;
                        }
                    }
                }
                let req = String::from_utf8_lossy(&buf);
                if req.starts_with("GET") {
                    let body = r#"{"object":"list","data":[{"id":"Qwen3.6-27B-Q4_K_M.gguf"}]}"#;
                    let _ = write!(
                        c,
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                } else {
                    let reply = if req.contains("MULTI_STEP_TEST")
                        && script_pending.swap(false, std::sync::atomic::Ordering::SeqCst)
                    {
                        "press ctrl+return\npress ctrl+return\ndone \"ok\"\n"
                    } else {
                        "say \"本机模型收到\"\ndone \"ok\"\n"
                    };
                    let chunk = serde_json::json!({"id":"x","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"content":reply}}]});
                    let sse = format!("data: {chunk}\n\ndata: [DONE]\n\n");
                    let _ = write!(
                        c,
                        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{sse}",
                        sse.len()
                    );
                }
            });
        }
    });
    port
}

#[test]
fn locmodel_is_found_and_plans() {
    if python().is_none() {
        eprintln!("skipped: set FREEFALL_PYTHON");
        return;
    }
    // The brain can request another screenshot and a follow-up plan.
    // Emit the two scripted commands only on the first turn of each task.
    let script_pending = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let port = fake_locmodel(script_pending.clone());
    let dir = std::env::temp_dir().join(format!("ff-app-locmodel-{}", std::process::id()));
    let settings = Settings {
        base_url: format!("http://127.0.0.1:{port}/v1"),
        model: "Qwen3.6-27B-Q4_K_M.gguf".into(),
        stt: "off".into(),
        ..Settings::default()
    };
    assert_eq!(settings.vendor, "locmodel");
    let b = brain::start(&settings, &Secrets::new(), None, &dir).expect("brain starts");
    let events = Arc::new(Mutex::new(Vec::<UiEvent>::new()));
    let sink = events.clone();
    let agent = Agent::spawn(Arc::new(move |e| sink.lock().unwrap().push(e)), Arc::new(fixture));
    let id = agent
        .submit(
            Request::Text("你好".into()),
            TaskOptions {
                brain_url: b.url.clone(),
                owner_token: Some(b.token.clone()),
                mode: Mode::DryRun,
                private: None,
                drive_consent: false,
                seconds: 40,
            },
        )
        .unwrap();
    let evs = wait_finished(&agent, &events, id);
    let (ok, reason) = finished(&evs, id);
    eprintln!("{evs:#?}");
    assert!(ok, "{reason}");
    assert!(
        evs.iter()
            .any(|e| matches!(e, UiEvent::Say { text, .. } if text.contains("本机模型收到"))),
        "the LocModel reply reached the panel"
    );
    let id = agent
        .submit(
            Request::Text("你好".into()),
            TaskOptions {
                brain_url: b.url.clone(),
                owner_token: Some(b.token.clone()),
                mode: Mode::Drive,
                private: None,
                drive_consent: true,
                seconds: 40,
            },
        )
        .unwrap();
    let evs = wait_finished(&agent, &events, id);
    assert!(finished(&evs, id).1.contains("未执行"), "{evs:#?}");

    // The same two send shortcuts, always on fake input. A grant belongs
    // to one task only. Declining the next task must stop before capture.
    let mut ids = std::collections::HashSet::new();
    for choice in [Approval::Allow, Approval::Deny, Approval::Stepwise] {
        script_pending.store(true, std::sync::atomic::Ordering::SeqCst);
        let id = agent.submit(Request::Text("MULTI_STEP_TEST".into()), TaskOptions {
            brain_url: b.url.clone(),
            owner_token: Some(b.token.clone()),
            mode: Mode::Drive,
            private: None,
            drive_consent: true,
            seconds: 40,
        }).unwrap();
        let events = finish_with(&agent, &events, id, choice);
        let mut prompts = Vec::new();
        let mut actions = 0;
        for ev in &events {
            match ev {
                UiEvent::Confirm { id: i, task, confirm_id, .. } if *i == id => {
                    assert!(ids.insert(confirm_id.clone()));
                    prompts.push(*task);
                }
                UiEvent::Command { id: i, ok: true, line, .. } if *i == id && line.starts_with("press ") => actions += 1,
                UiEvent::Label { id: i, .. } if *i == id => assert_ne!(choice, Approval::Deny),
                _ => {}
            }
        }
        assert_eq!(prompts, if choice == Approval::Stepwise { vec![true, false] } else { vec![true] }, "{events:#?}");
        assert_eq!(actions, if choice == Approval::Allow { 2 } else { 0 }, "{events:#?}");
    }
    drop(b);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "requires a local LocModel vision server and the bundled brain"]
fn local_vision_drive_with_speech_enabled() {
    assert!(python().is_some(), "set FREEFALL_PYTHON to the bundled python.exe");
    let model = freefall_desktop::locmodel::detect()
        .into_iter()
        .find(|m| m.vision == Some(true) && !m.models.is_empty())
        .expect("LocModel vision server");
    let settings = Settings {
        base_url: model.base_url,
        model: model.models[0].clone(),
        stt: "whisper:small".into(),
        ..Settings::default()
    };
    let dir = std::env::temp_dir().join(format!("ff-vision-{}", std::process::id()));
    let b = brain::start(&settings, &Secrets::new(), None, &dir).expect("brain starts");
    let events = Arc::new(Mutex::new(Vec::<UiEvent>::new()));
    let sink = events.clone();
    let agent = Agent::spawn(Arc::new(move |e| sink.lock().unwrap().push(e)), Arc::new(fixture));
    let id = agent
        .submit(
            Request::Text("点击蓝色矩形一次，然后结束".into()),
            TaskOptions {
                brain_url: b.url.clone(),
                owner_token: Some(b.token.clone()),
                mode: Mode::Drive,
                private: None,
                drive_consent: true,
                seconds: 45,
            },
        )
        .unwrap();
    let evs = wait_finished(&agent, &events, id);
    eprintln!("{evs:#?}");
    assert!(finished(&evs, id).0);
    assert!(
        evs.iter()
            .any(|e| matches!(e, UiEvent::Command { line, ok: true, detail, .. }
        if line.starts_with("click ") && detail == "hid-events"))
    );
    drop(b);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
#[ignore = "captures the real screen in dry-run with the local fake provider"]
fn repeated_windows_capture() {
    assert!(python().is_some(), "set FREEFALL_PYTHON to the bundled python.exe");
    let settings = Settings {
        vendor: "fake".into(),
        model: "demo".into(),
        stt: "whisper:small".into(),
        log_sessions: false,
        ..Settings::default()
    };
    let dir = std::env::temp_dir().join(format!("ff-screen-{}", std::process::id()));
    let b = brain::start(&settings, &Secrets::new(), None, &dir).expect("brain starts");
    let events = Arc::new(Mutex::new(Vec::<UiEvent>::new()));
    let sink = events.clone();
    let agent = Agent::spawn(
        Arc::new(move |e| sink.lock().unwrap().push(e)),
        Arc::new(freefall_desktop::platform::prepare),
    );
    for _ in 0..5 {
        let id = agent
            .submit(
                Request::Text("hi".into()),
                TaskOptions {
                    brain_url: b.url.clone(),
                    owner_token: Some(b.token.clone()),
                    mode: Mode::DryRun,
                    private: None,
                    drive_consent: false,
                    seconds: 20,
                },
            )
            .unwrap();
        let evs = wait_finished(&agent, &events, id);
        assert!(finished(&evs, id).0, "{evs:#?}");
        assert!(
            evs.iter()
                .any(|e| matches!(e, UiEvent::Command { id: i, line, ok: true, detail, .. }
            if *i == id && line.starts_with("click ") && detail.starts_with("dry-run")))
        );
    }
    drop(b);
    let _ = std::fs::remove_dir_all(&dir);
}
