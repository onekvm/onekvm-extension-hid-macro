use crate::{core::Core, engine, parser, queue_run_with_core, storage};
use base64::Engine;
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[test]
fn status_poll_keeps_the_persisted_result_when_the_runner_exits_during_the_call() {
    let d = Directory::new();
    for state in ["completed", "cancelled", "failed"] {
        let status = engine::Status { state: state.into(), run_id: "finished-run".into(), error: "terminal detail".into(), ..Default::default() };
        storage::atomic(&d.0.join("last-run.json"), &serde_json::to_vec(&status).unwrap()).unwrap();
        let result = crate::resolve_worker_status(&d.0, Err("EOF while parsing a value".into())).unwrap();
        assert_eq!(result["state"], state);
        assert_eq!(result["run_id"], "finished-run");
        assert_eq!(result["error"], "terminal detail");
    }
    let status = engine::Status { state: "running".into(), ..Default::default() };
    storage::atomic(&d.0.join("last-run.json"), &serde_json::to_vec(&status).unwrap()).unwrap();
    assert!(crate::resolve_worker_status(&d.0, Err("invalid worker response".into())).is_err());
}

#[test]
fn public_requests_reject_malformed_or_unscoped_actions_before_side_effects() {
    let digest = "a".repeat(64);
    for (method, request) in [
        (
            "import_script",
            json!({"filename":"ok.txt", "content":"", "replace":"true"}),
        ),
        (
            "import_script",
            json!({"filename":"ok.txt", "content":"", "expected_hash":null}),
        ),
        ("delete_script", json!({"id":digest, "force":true})),
        ("validate_script", json!({"id":digest, "hash":false})),
        ("run_script", json!({"id":digest, "hash":digest})),
        (
            "run_script",
            json!({"id":digest, "hash":"stale", "operator_ticket":"grant"}),
        ),
        ("stop_run", json!({})),
        ("continue_run", json!({"run_id":null})),
        ("run_status", json!([])),
    ] {
        assert!(
            crate::requests::validate(method, &request).is_err(),
            "{method}: {request}"
        );
    }
    assert!(crate::requests::validate(
        "run_script",
        &json!({"id":digest,"hash":digest,"operator_ticket":"grant"})
    )
    .is_ok());
    assert!(crate::requests::validate("stop_run", &json!({"run_id":"current"})).is_ok());
    let d = Directory::new();
    let core = MockCore::new(None);
    let runtime = Directory::new();
    let file = import(&d.0, "safe.txt", b"REM original\n", false).unwrap();
    assert!(queue_run_with_core(
        &d.0,
        &runtime.0,
        &json!({"id":file.id, "hash":file.hash}),
        &core.core
    )
    .is_err());
    assert!(!runtime.0.join("run-job.json").exists());
    assert!(!runtime.0.join("last-run.json").exists());
}

#[test]
fn mcp_tools_use_public_methods_without_exposing_operator_tickets() {
    let manifest: Value = serde_json::from_str(include_str!("../manifest.json.in")).unwrap();
    let tools = manifest["contributions"].as_array().unwrap();
    assert_eq!(tools.len(), 9);
    let mut ids = std::collections::HashSet::new();
    for tool in tools {
        assert_eq!(tool["point"], "extend.mcp");
        assert_eq!(tool["version"], 1);
        assert!(ids.insert(tool["id"].as_str().unwrap()));
        assert!(manifest["methods"]
            .get(tool["method"].as_str().unwrap())
            .is_some());
        assert_eq!(tool["data"]["inputSchema"]["additionalProperties"], false);
        let data = &tool["data"];
        for locale in ["default", "zh", "zh-TW"] {
            for (field, limit) in [("title", 256), ("description", 2048)] {
                let text = data["i18n"][locale][field].as_str().unwrap();
                assert!(!text.is_empty() && text.len() <= limit);
                if locale == "default" {
                    assert_eq!(text, data[field].as_str().unwrap());
                }
            }
        }
        assert!(tool["data"]["inputSchema"]["properties"]
            .get("operator_ticket")
            .is_none());
    }
    for method in ["stop_run", "continue_run"] {
        let tool = tools.iter().find(|tool| tool["method"] == method).unwrap();
        assert_eq!(tool["data"]["inputSchema"]["required"], json!(["run_id"]));
    }
}
struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!(
            "onekvm-macro-test-{}-{}",
            std::process::id(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn flipper_physical_lines_aliases_and_requirements() {
    let parsed = parser::parse("original.txt", b"\tREM comment\r\n\r\n STRING  spaced \r\nCTRL-ALT DELETE\r\nF24\r\nHOLD LEFT_CLICK\r\nMEDIA FN\r\nGLOBE SPACE\r\nALTCHAR 065").unwrap();
    assert_eq!(parsed.lines.len(), 9);
    assert_eq!(parsed.lines[2].number, 3);
    assert!(
        matches!(&parsed.lines[2].operation, parser::Command::String(s, false) if s == " spaced ")
    );
    assert!(matches!(
        parsed.lines[3].operation,
        parser::Command::Chord(5, Some(parser::Key::Usage(0x4c)))
    ));
    assert!(matches!(
        parsed.lines[4].operation,
        parser::Command::Chord(0, Some(parser::Key::Usage(0x73)))
    ));
    for capability in ["mouse", "consumer", "globe", "extended_keys", "leds"] {
        assert!(parsed.requirements.iter().any(|r| r == capability));
    }
    let wrapped = parser::parse("mouse.txt", b"MOUSE_MOVE 128 -129\nMOUSE_SCROLL 256\n").unwrap();
    assert!(matches!(
        wrapped.lines[0].operation,
        parser::Command::MouseMove(-128, 127)
    ));
    assert!(matches!(
        wrapped.lines[1].operation,
        parser::Command::MouseScroll(0)
    ));
}

#[test]
fn parser_rejects_invalid_bytes_ranges_and_identity_placement() {
    for source in [
        &b"STRING \xff"[..],
        &b"STRING a\0"[..],
        &b"DELAY 0"[..],
        &b"REPEAT 0"[..],
        &b"DELAY 2147483648"[..],
        &b"REM\nID 1234:5678"[..],
        &b"MEDIA UNKNOWN"[..],
        &b"WAIT_FOR_BUTTON_PRESS extra"[..],
        &b"HID_KEYBOARD 0 118"[..],
        &b"HID_MOUSE 32 0 0 0"[..],
        &b"MOUSE_MOVE_ABSOLUTE 0 32768 0"[..],
    ] {
        assert!(parser::parse("rejected.txt", source).is_err(), "{source:?}");
    }
    let error = parser::parse("source.txt", b"REM\n\nMOUSE_MOVE bad 0").unwrap_err();
    assert!(error.contains("source.txt: line 3") && error.contains("MOUSE_MOVE"));
}

#[test]
fn recorded_hid_reports_preserve_keyboard_and_mouse_states() {
    let script = parser::parse("recording.txt", b"HID_KEYBOARD 2 4\nDELAY 50\nHID_KEYBOARD 0\nHID_MOUSE 1 5 -4 0\nHID_MOUSE 0 0 0 0\nMOUSE_MOVE_ABSOLUTE 1 32767 100\nHID_ABSOLUTE 0 32767 100\n").unwrap();
    assert!(
        matches!(&script.lines[0].operation, parser::Command::HidKeyboard(2, keys) if keys == &[4])
    );
    assert!(matches!(
        script.lines[3].operation,
        parser::Command::HidMouse(1, 5, -4, 0)
    ));
    assert!(matches!(
        script.lines[5].operation,
        parser::Command::HidAbsolute(1, 32767, 100)
    ));
    assert!(script
        .requirements
        .iter()
        .any(|requirement| requirement == "mouse"));
    assert!(script
        .requirements
        .iter()
        .any(|requirement| requirement == "absolute_mouse"));
}

#[test]
fn queued_run_keeps_its_script_snapshot_without_an_idle_worker() {
    let d = Directory::new();
    let core = MockCore::new(None);
    let runtime = Directory::new();
    let file = import(&d.0, "macro.txt", b"REM original\n", false).unwrap();
    let request = json!({"id": file.id, "hash": file.hash, "operator_ticket": "test-ticket"});
    let status = queue_run_with_core(&d.0, &runtime.0, &request, &core.core).unwrap();
    assert_eq!(status.state, "running");
    assert!(queue_run_with_core(&d.0, &runtime.0, &request, &core.core).is_err());
    import(&d.0, "macro.txt", b"REM replacement\n", true).unwrap();
    let job: Value =
        serde_json::from_slice(&fs::read(runtime.0.join("run-job.json")).unwrap()).unwrap();
    let source = base64::engine::general_purpose::STANDARD
        .decode(job["source"].as_str().unwrap())
        .unwrap();
    assert_eq!(source, b"REM original\n");
    assert_eq!(job["run_id"], status.run_id);
}

#[test]
fn storage_preserves_original_and_checks_replacement_hash_and_symlinks() {
    let d = Directory::new();
    let original = b"\tREM\r\n\r\nSTRING ab";
    let first = import(&d.0, "original.txt", original, false).unwrap();
    assert_eq!(
        storage::read(&d.0, &first.id, Some(&first.hash)).unwrap().1,
        original
    );
    assert!(import(&d.0, "original.txt", b"F13\n", false).is_err());
    let replaced = import(&d.0, "original.txt", b"F13\n", true).unwrap();
    assert_eq!(replaced.id, first.id);
    assert!(storage::read(&d.0, &first.id, Some(&first.hash))
        .err()
        .unwrap()
        .contains("replaced"));
    let content =
        d.0.join("scripts")
            .join(format!("{}-{}.txt", replaced.id, replaced.hash));
    fs::remove_file(&content).unwrap();
    let outside = d.0.join("outside");
    fs::write(&outside, b"F13\n").unwrap();
    std::os::unix::fs::symlink(&outside, &content).unwrap();
    assert!(storage::read(&d.0, &replaced.id, None)
        .err()
        .unwrap()
        .contains("regular"));
    for name in ["../outside.txt", "bad.bin", "bad\0.txt"] {
        assert!(import(&d.0, name, b"REM\n", false).is_err());
    }
}

#[test]
fn storage_enforces_byte_and_quantity_limits() {
    let d = Directory::new();
    assert!(import(&d.0, "empty.txt", b"", false).is_err());
    assert!(import(&d.0, &format!("{}.txt", "a".repeat(252)), b"REM\n", false).is_err());
    let max = format!("REM {}", "a".repeat(storage::MAX_BYTES - 4));
    import(&d.0, "max.txt", max.as_bytes(), false).unwrap();
    assert!(import(
        &d.0,
        "large.txt",
        &vec![b'a'; storage::MAX_BYTES + 1],
        false
    )
    .is_err());
    for i in 1..storage::MAX_SCRIPTS {
        import(&d.0, &format!("file-{i}.txt"), b"REM\n", false).unwrap();
    }
    assert!(import(&d.0, "overflow.txt", b"REM\n", false)
        .err()
        .unwrap()
        .contains("128"));
    import(&d.0, "file-1.txt", b"REM replacement\n", true).unwrap();
}

#[test]
fn failed_script_publication_keeps_the_library_intact() {
    let d = Directory::new();
    assert!(storage::list(&d.0).unwrap().is_empty());
    let directory = d.0.join("scripts");
    assert!(!directory.exists());
    let original = import(&d.0, "original.txt", b"REM original\r\n", false).unwrap();
    let bytes = b"REM new\n";
    let (new, _) = storage::prepare_import(&d.0, "new.txt", bytes, false, None).unwrap();
    let id = storage::digest(b"new.txt");
    let metadata = directory.join(format!("{id}.json"));
    fs::create_dir(&metadata).unwrap();
    assert!(new.save(&d.0, bytes).is_err());
    fs::remove_dir(&metadata).unwrap();
    assert_eq!(fs::read_dir(&directory).unwrap().count(), 2);
    assert_eq!(storage::read(&d.0, &original.id, None).unwrap().1, b"REM original\r\n");
}

type Calls = Arc<Mutex<Vec<(String, Value, Instant)>>>;
struct MockCore {
    core: Core,
    calls: Calls,
    live: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    _directory: Directory,
}
impl MockCore {
    fn new(fault: Option<&'static str>) -> Self {
        let d = Directory::new();
        let socket = d.0.join("core.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        listener.set_nonblocking(true).unwrap();
        let calls: Calls = Arc::new(Mutex::new(vec![]));
        let observed = calls.clone();
        let live = Arc::new(AtomicBool::new(true));
        let alive = live.clone();
        let thread = std::thread::spawn(move || {
            while alive.load(Ordering::Acquire) {
                let (mut socket, _) = match listener.accept() {
                    Ok(s) => s,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(1));
                        continue;
                    }
                    Err(e) => panic!("{e}"),
                };
                let mut input = BufReader::new(socket.try_clone().unwrap());
                let mut line = String::new();
                input.read_line(&mut line).unwrap();
                let endpoint = line
                    .split_whitespace()
                    .nth(1)
                    .unwrap()
                    .rsplit('/')
                    .next()
                    .unwrap()
                    .to_owned();
                let mut length = 0;
                loop {
                    line.clear();
                    input.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    if let Some(n) = line.strip_prefix("Content-Length: ") {
                        length = n.trim().parse().unwrap();
                    }
                }
                let mut body = vec![0; length];
                input.read_exact(&mut body).unwrap();
                let body: Value = serde_json::from_slice(&body).unwrap();
                observed
                    .lock()
                    .unwrap()
                    .push((endpoint.clone(), body, Instant::now()));
                let failed = fault == Some(endpoint.as_str());
                let response = serde_json::to_vec(&if failed {
                    json!({"error":"injected transport failure"})
                } else if endpoint == "leds" {
                    json!({"known":true,"caps_lock":false,"num_lock":true})
                } else {
                    json!({"status":"ok"})
                })
                .unwrap();
                write!(
                    socket,
                    "HTTP/1.1 {} OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    if failed { 500 } else { 200 },
                    response.len()
                )
                .unwrap();
                socket.write_all(&response).unwrap();
            }
        });
        Self {
            core: Core::for_test(socket),
            calls,
            live,
            thread: Some(thread),
            _directory: d,
        }
    }
    fn reports(&self) -> Vec<(Value, Instant)> {
        let mut reports = Vec::new();
        for (action, body, time) in self.calls.lock().unwrap().iter() {
            if action == "report" {
                reports.push((body["report"].clone(), *time));
            } else if action == "reports" {
                let gap = body["gap_ms"].as_u64().unwrap_or(0);
                for (index, report) in body["reports"].as_array().into_iter().flatten().enumerate() {
                    reports.push((
                        report.clone(),
                        *time + Duration::from_millis(gap.saturating_mul(index as u64)),
                    ));
                }
            }
        }
        reports
    }
    fn releases(&self) -> usize {
        self.calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(a, _, _)| a == "release")
            .count()
    }
}
impl Drop for MockCore {
    fn drop(&mut self) {
        self.live.store(false, Ordering::Release);
        self.thread.take().unwrap().join().unwrap();
    }
}
fn snapshot() -> Value {
    let mut value = json!({"lease":"fixture-lease","mapping":{}});
    for (i, c) in "abcdef".chars().enumerate() {
        value["mapping"][c.to_string()] = json!({"normal":[{"modifiers":0,"keys":[4+i]}, {"modifiers":0,"keys":[]}], "caps_lock":[{"modifiers":2,"keys":[4+i]}]});
    }
    value
}
fn task(d: &Directory) -> Arc<engine::Task> {
    engine::Task::new(
        d.0.clone(),
        engine::Status {
            filename: "fixture.txt".into(),
            state: "running".into(),
            ..Default::default()
        },
    )
}
fn until(mut predicate: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(3);
    while !predicate() {
        assert!(Instant::now() < end, "worker did not reach expected state");
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn executor_repeat_and_one_shot_default_string_timing() {
    let core = MockCore::new(None);
    let d = Directory::new();
    let task = task(&d);
    let script = parser::parse("fixture.txt", b"HOLD SHIFT\nF13\nREPEAT 2\nRELEASE SHIFT\nSTRING_DELAY 70\nSTRING ab\nSTRING cd\nDEFAULT_STRING_DELAY 50\nSTRING ef\nREPEAT 1").unwrap();
    engine::validate(&script, &snapshot(), "fixture.txt").unwrap();
    engine::run(core.core.clone(), script, snapshot(), task.clone());
    assert_eq!(task.status().state, "completed");
    assert_eq!(core.releases(), 1);
    let reports = core.reports();
    assert_eq!(
        reports
            .iter()
            .filter(|(r, _)| r["keys"] == json!([0x68]))
            .count(),
        3
    );
    let times = |key| {
        reports
            .iter()
            .filter(|(r, _)| r["keys"] == json!([key]))
            .map(|(_, t)| *t)
            .collect::<Vec<_>>()
    };
    assert!(times(5)[0].duration_since(times(4)[0]) >= Duration::from_millis(60));
    assert!(times(7)[0].duration_since(times(6)[0]) < Duration::from_millis(60));
    assert_eq!(times(8).len(), 2);
    assert_eq!(times(9).len(), 2);
    for i in 0..2 {
        assert!(times(9)[i].duration_since(times(8)[i]) >= Duration::from_millis(40));
    }
}

#[test]
fn cancellation_interrupts_long_delay_and_requests_release() {
    let core = MockCore::new(None);
    let d = Directory::new();
    let task = task(&d);
    let run_task = task.clone();
    let client = core.core.clone();
    let worker = std::thread::spawn(move || {
        engine::run(
            client,
            parser::parse("fixture.txt", b"HOLD SHIFT\nDELAY 2147483647").unwrap(),
            snapshot(),
            run_task,
        )
    });
    until(|| !core.reports().is_empty());
    let start = Instant::now();
    task.cancel("cancelled by user");
    worker.join().unwrap();
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(task.status().state, "cancelled");
    assert_eq!(core.releases(), 1);
}

#[test]
fn waiting_continue_fault_and_release_failure_are_terminal() {
    let core = MockCore::new(None);
    let d = Directory::new();
    let task = task(&d);
    let client = core.core.clone();
    let running = task.clone();
    let worker = std::thread::spawn(move || {
        engine::run(
            client,
            parser::parse("fixture.txt", b"WAIT_FOR_BUTTON_PRESS\nF14").unwrap(),
            snapshot(),
            running,
        )
    });
    until(|| task.status().state == "waiting-for-user");
    assert!(core.reports().is_empty());
    task.resume().unwrap();
    worker.join().unwrap();
    assert_eq!(task.status().state, "completed");
    for fault in ["report", "release"] {
        let core = MockCore::new(Some(fault));
        let d = Directory::new();
        let t = engine::Task::new(
            d.0.clone(),
            engine::Status {
                filename: "fault.txt".into(),
                ..Default::default()
            },
        );
        engine::run(
            core.core.clone(),
            parser::parse("fault.txt", b"HOLD SHIFT").unwrap(),
            snapshot(),
            t.clone(),
        );
        assert_eq!(t.status().state, "failed");
        assert!(t.status().error.contains("transport failure"));
        assert_eq!(core.releases(), 1);
    }
}

#[test]
fn preflight_rejects_rollover_and_combined_delay_before_execution() {
    for source in [
        "HOLD a\nHOLD b\nHOLD c\nHOLD d\nHOLD e\nHOLD f",
        "DEFAULT_DELAY 2147483647\nDELAY 1",
        "REPEAT 1",
    ] {
        let script = parser::parse("preflight.txt", source.as_bytes()).unwrap();
        assert!(engine::validate(&script, &snapshot(), "preflight.txt").is_err());
    }
}

#[test]
fn acquisition_failure_is_not_attributed_to_the_first_script_line() {
    let core = MockCore::new(Some("acquire"));
    let script = parser::parse("switch.txt", b"SCROLLLOCK\nDELAY 100\nSCROLLLOCK\n").unwrap();
    let error = engine::prepare(&core.core, &script, true, "test-ticket").unwrap_err();
    assert!(error.contains("unable to acquire HID control"));
    assert!(!error.contains("line 1"));
}

#[test]
fn standard_recording_replays_key_holds_drag_and_wheel_without_stuck_state() {
    let core = MockCore::new(None);
    let d = Directory::new();
    let task = task(&d);
    let script = parser::parse("recording.txt", b"HOLD SHIFT\nHOLD a\nDELAY 25\nRELEASE a\nRELEASE SHIFT\nHOLD LEFTCLICK\nMOUSE_MOVE 3 -2\nMOUSE_SCROLL 1\nRELEASE LEFTCLICK\n").unwrap();
    engine::validate(&script, &snapshot(), "recording.txt").unwrap();
    engine::run(core.core.clone(), script, snapshot(), task.clone());
    assert_eq!(task.status().state, "completed");
    let reports = core.reports();
    assert!(reports.iter().any(|(r, _)| r["modifiers"] == 2 && r["keys"] == json!([4])));
    assert!(reports.iter().any(|(r, _)| r["buttons"] == 1 && r["x"] == 3 && r["y"] == -2));
    assert!(reports.iter().any(|(r, _)| r["buttons"] == 1 && r["wheel"] == 1));
    assert_eq!(reports.last().unwrap().0["buttons"], 0);
    assert_eq!(core.releases(), 1);
}

fn import(
    root: &Path,
    name: &str,
    bytes: &[u8],
    replace: bool,
) -> Result<storage::ScriptFile, String> {
    let (prepared, _) = storage::prepare_import(root, name, bytes, replace, None)?;
    prepared.save(root, bytes)
}
