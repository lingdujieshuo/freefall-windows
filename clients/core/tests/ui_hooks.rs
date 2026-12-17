//! The hooks a desktop UI adds to a session: asking the user about
//! confirmations, showing pointer targets and drawings on an overlay,
//! push-to-talk audio, and the owner proof in session.create.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use freefall_client_core::fakes;
use freefall_client_core::lines;
use freefall_client_core::media::{self, MediaKind};
use freefall_client_core::protocol::Mode;
use freefall_client_core::session::Overlay;
use freefall_client_core::transport::{Incoming, MemTransport, Transport, mem_pair};
use freefall_client_core::{Client, ClientConfig};
use serde_json::{Value, json};

const T: Duration = Duration::from_millis(200);

fn say(brain: &mut MemTransport, kind: &str, data: Value) {
    let env = json!({"type": kind, "id": "evt_b", "session": "s_1", "ts": 1.0, "data": data});
    brain.send_text(env.to_string()).unwrap();
}

fn next(brain: &mut MemTransport) -> Incoming {
    brain.recv(T).unwrap().expect("client sent nothing")
}

fn text(brain: &mut MemTransport) -> (String, Value) {
    loop {
        if let Incoming::Text(t) = next(brain) {
            let v: Value = serde_json::from_str(&t).unwrap();
            return (v["type"].as_str().unwrap().to_string(), v["data"].clone());
        }
    }
}

fn session(mode: Mode, owner: bool) -> (Client<MemTransport>, MemTransport, Value) {
    let (client_end, mut brain) = mem_pair();
    let (backends, _) = fakes::backends(None);
    let mut cfg = ClientConfig::new("freefall-windows/0.2");
    cfg.mode = mode;
    if owner {
        cfg.owner = Some(("n".repeat(48), "p".repeat(64)));
    }
    say(&mut brain, "session.created", json!({"session": "s_1", "brain": "freefall/0.2"}));
    let mut c = Client::new(cfg, client_end, backends);
    c.start(Duration::from_secs(1)).unwrap();
    let (kind, create) = text(&mut brain);
    assert_eq!(kind, "session.create");
    (c, brain, create)
}

#[test]
fn the_owner_proof_goes_in_session_create_only_when_set() {
    let (_, _, create) = session(Mode::DryRun, true);
    assert_eq!(create["owner_nonce"], json!("n".repeat(48)));
    assert_eq!(create["owner_proof"], json!("p".repeat(64)));
    let (_, _, create) = session(Mode::DryRun, false);
    assert!(create.get("owner_nonce").is_none() && create.get("owner_proof").is_none());
}

#[test]
fn the_user_answers_confirmations() {
    let (mut c, mut brain, _) = session(Mode::DryRun, false);
    let asked = Rc::new(RefCell::new(Vec::new()));
    let a = asked.clone();
    c.set_confirmer(Box::new(move |r| {
        a.borrow_mut().push(r.summary.clone());
        r.summary.contains("ok")
    }));
    for (summary, approved) in [("press return (ok)", true), ("delete everything", false)] {
        say(
            &mut brain,
            "confirm.request",
            json!({"confirm_id": summary, "summary": summary, "countdown_s": 30}),
        );
        c.pump(T).unwrap();
        let (kind, reply) = text(&mut brain);
        assert_eq!(kind, "confirm.reply");
        assert_eq!(reply["approved"], json!(approved), "{summary}");
    }
    assert_eq!(asked.borrow().len(), 2);
}

#[test]
fn pointer_lines_and_drawings_reach_the_overlay() {
    let (mut c, mut brain, _) = session(Mode::Guide, false);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    c.set_observer(Box::new(move |o| s.borrow_mut().push(o)));
    assert!(c.capture_once().unwrap());
    let cmds = json!([
        {"cmd_id": "1", "line": "point 100 50", "frame_seq": 1},
        {"cmd_id": "2", "line": "circle 10 10 5 \"here\"", "frame_seq": 1},
        {"cmd_id": "3", "line": "arrow 0 0 20 20", "frame_seq": 1},
        {"cmd_id": "4", "line": "highlight 1 2 30 40", "frame_seq": 1},
        {"cmd_id": "5", "line": "clear", "frame_seq": 1},
        {"cmd_id": "6", "line": "click 100 50", "frame_seq": 1}
    ]);
    say(&mut brain, "computer.commands", json!({ "cmds": cmds }));
    c.pump(T).unwrap();
    let results = loop {
        let (kind, data) = text(&mut brain);
        if kind == "computer.command.results" {
            break data["results"].as_array().unwrap().clone();
        }
    };
    let vias: Vec<Value> = results.iter().map(|r| r["observed"]["via"].clone()).collect();
    assert!(vias[..5].iter().all(|v| v == "overlay"), "{results:?}");
    assert_eq!(results[5]["ok"], json!(false), "guide never acts: {results:?}");
    let seen = seen.borrow();
    assert!(matches!(seen[0], Overlay::Point { ref cmd_id, .. } if cmd_id == "1"), "{seen:?}");
    assert!(matches!(seen[1], Overlay::Circle { .. }));
    assert!(matches!(seen[2], Overlay::Arrow { .. }));
    assert!(matches!(seen[3], Overlay::Highlight { .. }));
    assert_eq!(seen[4], Overlay::Clear);
    assert!(matches!(seen[5], Overlay::Point { ref cmd_id, .. } if cmd_id == "6"), "shown, then refused");
}

#[test]
fn push_to_talk_sends_pcm_then_the_end() {
    let (mut c, mut brain, _) = session(Mode::DryRun, false);
    c.send_audio(&[1, 0, 2, 0]).unwrap();
    c.send_audio(&[]).unwrap(); // nothing sent
    assert!(c.send_audio(&[1]).is_err(), "PCM16 is whole samples");
    match next(&mut brain) {
        Incoming::Binary(b) => {
            let (kind, _, seq, payload) = media::decode(&b).unwrap();
            assert_eq!((kind, seq, payload), (MediaKind::AudioIn, 1, &[1u8, 0, 2, 0][..]));
        }
        other => panic!("{other:?}"),
    }
    c.end_audio().unwrap();
    assert_eq!(text(&mut brain).0, "input.audio.end");
}

#[test]
fn drawing_numbers_skip_quoted_text() {
    assert_eq!(lines::numbers("circle 10 20 5 \"a 7 b\""), vec![10.0, 20.0, 5.0]);
    assert_eq!(lines::numbers("arrow 1,2, 3.5 4"), vec![1.0, 2.0, 3.5, 4.0]);
    assert!(lines::numbers("clear").is_empty());
}
