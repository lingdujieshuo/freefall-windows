//! The app's brain manager and agent against the real Python brain with the
//! scripted fake model (no key, loopback only) and the core's fake OS
//! backends. Runs when FREEFALL_PYTHON points at a Python with the brain
//! installed (`pip install -e .` at the repo root); skipped otherwise.

use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use freefall_client_core::protocol::Mode;
use freefall_desktop::agent::{Agent, Request, TaskOptions, UiEvent};
use freefall_desktop::secrets::Secrets;
use freefall_desktop::settings::Settings;
use freefall_desktop::{brain, platform};

fn python() -> Option<String> {
    std::env::var("FREEFALL_PYTHON").ok().filter(|p| !p.is_empty())
}

fn wait_finished(events: &Arc<Mutex<Vec<UiEvent>>>, id: u64) -> Vec<UiEvent> {
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        let evs = events.lock().unwrap().clone();
        if evs.iter().any(|e| matches!(e, UiEvent::Finished { id: i, .. } if *i == id)) {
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
    let agent = Agent::spawn(
        Arc::new(move |e| sink.lock().unwrap().push(e)),
        Arc::new(platform::prepare),
    );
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
    assert!(agent.submit(Request::Text("again".into()), opts(Mode::DryRun)).is_err(), "one task at a time");
    let evs = wait_finished(&events, id);
    let (ok, reason) = finished(&evs, id);
    assert!(ok, "dry run: {reason}\n{evs:#?}");
    assert!(evs.iter().any(|e| matches!(e, UiEvent::Started { id: i, .. } if *i == id)));
    let cmds: Vec<_> = evs
        .iter()
        .filter_map(|e| match e {
            UiEvent::Command { id: i, line, ok, detail, .. } if *i == id => Some((line.clone(), *ok, detail.clone())),
            _ => None,
        })
        .collect();
    assert!(!cmds.is_empty(), "the demo plans commands: {evs:#?}");
    assert!(cmds.iter().all(|(line, _, _)| !line.starts_with("00")), "lines, not ids: {cmds:?}");
    eprintln!("dry-run commands: {cmds:#?}");

    // 2. Drive, with the owner proof: the brain accepts the session (the
    // scripted model itself then stays in dry-run, a brain rule), while a
    // client without the proof is refused Drive outright.
    let id = agent.submit(Request::Text("hi".into()), opts(Mode::Drive)).unwrap();
    let evs = wait_finished(&events, id);
    let (ok, reason) = finished(&evs, id);
    assert!(!ok && reason.starts_with("dry_run_only"), "owner drive session: {reason}");
    let mut stranger = opts(Mode::Drive);
    stranger.owner_token = None;
    let id = agent.submit(Request::Text("hi".into()), stranger).unwrap();
    let evs = wait_finished(&events, id);
    let (ok, reason) = finished(&evs, id);
    assert!(!ok && !reason.starts_with("dry_run_only"), "no proof, no session: {reason}");
    eprintln!("stranger: {reason}");

    // 3. Push to talk: PCM goes up, the fake STT hears "search".
    let (tx, rx) = channel();
    let id = agent.submit(Request::Voice(rx), opts(Mode::DryRun)).unwrap();
    let tone: Vec<i16> = (0..24_000).map(|i| (((i as f32) * 0.06).sin() * 12_000.0) as i16).collect();
    for chunk in tone.chunks(2400) {
        tx.send(freefall_desktop::voice::to_bytes(chunk)).unwrap();
        std::thread::sleep(Duration::from_millis(20));
    }
    drop(tx);
    let evs = wait_finished(&events, id);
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
    let evs = wait_finished(&events, id);
    eprintln!("after stop: {:?}", finished(&evs, id));

    assert!(b.exited().is_none(), "the brain is still up");
    drop(b);
    let _ = std::fs::remove_dir_all(&dir);
}
