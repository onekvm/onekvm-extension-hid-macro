use crate::core::Core;
use crate::parser::{Command, Held, Key, Line, Script};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Status {
    pub run_id: String,
    pub filename: String,
    pub script_id: String,
    pub hash: String,
    pub state: String,
    pub current_line: usize,
    pub total_lines: usize,
    pub layout: String,
    pub error: String,
}
pub struct RunControl {
    pub status: Status,
    cancelled: Option<String>,
    resume: bool,
}
pub struct Task {
    pub data: Mutex<RunControl>,
    pub signal: Condvar,
    pub root: PathBuf,
}
impl Task {
    pub fn new(root: PathBuf, status: Status) -> Arc<Self> {
        Arc::new(Self {
            data: Mutex::new(RunControl {
                status,
                cancelled: None,
                resume: false,
            }),
            signal: Condvar::new(),
            root,
        })
    }
    pub fn status(&self) -> Status {
        self.data.lock().expect("run status").status.clone()
    }
    pub fn cancel(&self, reason: &str) {
        self.data.lock().expect("run control").cancelled = Some(reason.into());
        self.signal.notify_all();
    }
    pub fn resume(&self) -> Result<(), String> {
        let mut control = self.data.lock().map_err(|_| "run control poisoned")?;
        if control.status.state != "waiting-for-user" {
            return Err("run is not waiting for user input".into());
        }
        control.resume = true;
        self.signal.notify_all();
        Ok(())
    }
    fn check(&self) -> Result<(), String> {
        self.data
            .lock()
            .map_err(|_| "run control poisoned")?
            .cancelled
            .clone()
            .map_or(Ok(()), Err)
    }
    fn delay(&self, milliseconds: u32) -> Result<(), String> {
        let end = Instant::now() + Duration::from_millis(milliseconds as u64);
        let mut control = self.data.lock().map_err(|_| "run control poisoned")?;
        loop {
            if let Some(error) = &control.cancelled {
                return Err(error.clone());
            }
            if Instant::now() >= end {
                return Ok(());
            }
            let duration = end.saturating_duration_since(Instant::now());
            control = self
                .signal
                .wait_timeout(control, duration)
                .map_err(|_| "run control poisoned")?
                .0;
        }
    }
    fn update(&self, line: usize, state: &str, error: &str) -> Result<(), String> {
        let mut control = self.data.lock().map_err(|_| "run status poisoned")?;
        control.status.current_line = line;
        control.status.state = state.into();
        control.status.error = error.into();
        crate::storage::atomic(
            &self.root.join("last-run.json"),
            &serde_json::to_vec(&control.status).map_err(|e| e.to_string())?,
        )
    }
    fn wait_for_user(&self, line: usize) -> Result<(), String> {
        self.update(line, "waiting-for-user", "")?;
        let mut control = self.data.lock().map_err(|_| "run control poisoned")?;
        while !control.resume {
            if let Some(error) = &control.cancelled {
                return Err(error.clone());
            }
            control = self
                .signal
                .wait(control)
                .map_err(|_| "run control poisoned")?;
        }
        control.resume = false;
        drop(control);
        self.update(line, "running", "")
    }
}

pub fn prepare(
    core: &Core,
    script: &Script,
    acquire: bool,
    operator_ticket: &str,
) -> Result<Value, String> {
    core.post(if acquire { "acquire" } else { "prepare" }, &json!({ "characters": script.characters,
        "requirements": script.requirements, "identity": script.identity, "operator_ticket": operator_ticket })).map_err(|error| {
        if acquire {
            return format!("{}: unable to acquire HID control: {error}", script.filename);
        }
        let line = script.lines.iter().find(|line| match &line.operation {
            Command::String(text, _) => text.chars().any(|c| error.contains(&format!("{c:?}"))),
            Command::Chord(_, Some(Key::Character(c))) | Command::SysRq(Key::Character(c)) | Command::Globe(Key::Character(c)) | Command::Hold(Held::Key(Key::Character(c))) | Command::Release(Held::Key(Key::Character(c))) => error.contains(&format!("{c:?}")),
            Command::AltChar(_) | Command::AltString(_) => error.contains("LED") || error.contains("NumLock"),
            Command::Identity(_) => error.contains("identity"),
            Command::Consumer(_) => error.contains("consumer"),
            Command::Globe(_) => error.contains("globe"),
            Command::MouseClick(_) | Command::MouseMove(_, _) | Command::MouseScroll(_)
            | Command::HidMouse(_, _, _, _) | Command::HidAbsolute(_, _, _) => error.contains("mouse"),
            _ => false,
        }).unwrap_or(&script.lines[0]);
        format!("{}: line {} · {}: {error}", script.filename, line.number, line.command)
    })
}
fn key_report(key: &Key, snapshot: &Value, caps_lock: bool) -> Result<(u8, Vec<u8>), String> {
    match key {
        Key::Usage(code) => Ok((0, vec![*code])),
        Key::Modifier(modifier) => Ok((*modifier, vec![])),
        Key::Character(c) => {
            let report = &snapshot["mapping"][c.to_string()]
                [if caps_lock { "caps_lock" } else { "normal" }][0];
            let modifiers = report["modifiers"]
                .as_u64()
                .ok_or_else(|| format!("Core did not map character {c:?}"))?
                as u8;
            let keys = report["keys"]
                .as_array()
                .ok_or("invalid Core key mapping")?
                .iter()
                .map(|key| key.as_u64().unwrap_or(0) as u8)
                .collect();
            Ok((modifiers, keys))
        }
    }
}
fn held_identity(held: &Held) -> String {
    serde_json::to_string(held).expect("held key serialization")
}
fn held_state(held: &[Held], snapshot: &Value) -> Result<(u8, Vec<u8>, u8), String> {
    let mut modifiers = 0;
    let mut keys = BTreeSet::new();
    let mut buttons = 0;
    for item in held {
        match item {
            Held::Mouse(button) => buttons |= button,
            Held::Key(key) => {
                let (modifier, codes) = key_report(key, snapshot, false)?;
                modifiers |= modifier;
                keys.extend(codes);
            }
        }
    }
    Ok((modifiers, keys.into_iter().collect(), buttons))
}
fn change_hold(held: &mut Vec<Held>, item: &Held, add: bool) -> Result<(), String> {
    let id = held_identity(item);
    if add {
        if !held.iter().any(|current| held_identity(current) == id) {
            held.push(item.clone());
        }
        if held.len() > 5 {
            return Err("at most five keyboard keys or mouse buttons may be held".into());
        }
    } else {
        held.retain(|current| held_identity(current) != id)
    }
    Ok(())
}
fn validate_operation(
    operation: &Command,
    held: &mut Vec<Held>,
    snapshot: &Value,
) -> Result<(), String> {
    match operation {
        Command::Hold(item) => change_hold(held, item, true)?,
        Command::Release(item) => change_hold(held, item, false)?,
        _ => {}
    }
    let (_, keys, _) = held_state(held, snapshot)?;
    let mut added = Vec::new();
    match operation {
        Command::Chord(_, Some(key)) | Command::Globe(key) => {
            added.extend(key_report(key, snapshot, false)?.1)
        }
        Command::SysRq(key) => {
            added.push(0x46);
            added.extend(key_report(key, snapshot, false)?.1);
        }
        Command::String(text, newline) => {
            for c in text.chars().chain(if *newline { Some('\n') } else { None }) {
                let character = c.to_string();
                if c == '\n' && !snapshot["mapping"][&character].is_object() {
                    if keys.len() == 6 && !keys.contains(&0x28) {
                        return Err("keyboard rollover limit exceeded".into());
                    }
                    continue;
                }
                let reports = snapshot["mapping"][&character]["normal"]
                    .as_array()
                    .ok_or("unmapped character")?;
                for report in reports {
                    let mut combined: BTreeSet<_> = keys.iter().copied().collect();
                    combined.extend(
                        report["keys"]
                            .as_array()
                            .ok_or("invalid Core character mapping")?
                            .iter()
                            .map(|key| key.as_u64().unwrap_or(0) as u8),
                    );
                    if combined.len() > 6 {
                        return Err("keyboard rollover limit exceeded".into());
                    }
                }
            }
        }
        _ => {}
    }
    let combined: BTreeSet<_> = keys.into_iter().chain(added).collect();
    if combined.len() > 6 {
        return Err("keyboard rollover limit exceeded".into());
    }
    Ok(())
}
pub fn validate(script: &Script, snapshot: &Value, filename: &str) -> Result<(), String> {
    let mut held = Vec::new();
    let mut previous: Option<&Line> = None;
    let mut default_delay = 0;
    for line in &script.lines {
        let mut apply = |operation: &Command| -> Result<(), String> {
            if let Command::DefaultDelay(delay) = operation {
                default_delay = *delay
            }
            if let Command::Delay(delay) = operation {
                if (*delay as u64 + default_delay as u64) > i32::MAX as u64 {
                    return Err("combined delay exceeds signed 32 bit range".into());
                }
            }
            validate_operation(operation, &mut held, snapshot)
        };
        let result = if let Command::Repeat(count) = &line.operation {
            let prev = previous.ok_or_else(|| {
                format!(
                    "{filename}: line {} · REPEAT: no previous line",
                    line.number
                )
            })?;
            // Repetition of a hold/release stabilizes after one application;
            // checking twice catches rollover without expanding huge counts.
            let mut result = Ok(());
            for _ in 0..(*count).min(2) {
                result = result.and_then(|_| apply(&prev.operation));
            }
            result
        } else {
            apply(&line.operation)
        };
        result.map_err(|error| {
            format!(
                "{filename}: line {} · {}: {error}",
                line.number, line.command
            )
        })?;
        previous = Some(line);
    }
    Ok(())
}

struct Executor<'a> {
    core: &'a Core,
    task: &'a Task,
    snapshot: &'a Value,
    lease: &'a str,
    held: Vec<Held>,
    default_delay: u32,
    string_delay: u32,
    default_string_delay: u32,
}
impl Executor<'_> {
    fn report(&self, report: Value) -> Result<(), String> {
        self.task.check()?;
        self.core
            .post("report", &json!({"lease": self.lease, "report": report}))
            .map(|_| ())
    }
    fn keyboard_report(&self, modifiers: u8, keys: &[u8]) -> Result<Value, String> {
        let (held_modifiers, held_keys, _) = held_state(&self.held, self.snapshot)?;
        let codes: BTreeSet<_> = held_keys.into_iter().chain(keys.iter().copied()).collect();
        Ok(json!({"kind": "keyboard", "modifiers": held_modifiers | modifiers, "keys": codes}))
    }
    fn append_character(&self, batch: &mut Vec<Value>, c: char, caps: bool) -> Result<(), String> {
        let character = c.to_string();
        if c == '\n' && !self.snapshot["mapping"][&character].is_object() {
            batch.push(self.keyboard_report(0, &[0x28])?);
            batch.push(self.keyboard_report(0, &[])?);
            return Ok(());
        }
        let reports = self.snapshot["mapping"][&character][if caps { "caps_lock" } else { "normal" }]
            .as_array()
            .ok_or("missing Core character mapping")?;
        for report in reports {
            let keys: Vec<u8> = report["keys"]
                .as_array()
                .ok_or("invalid Core character mapping")?
                .iter()
                .map(|key| key.as_u64().unwrap_or(0) as u8)
                .collect();
            batch.push(self.keyboard_report(
                report["modifiers"].as_u64().unwrap_or(0) as u8,
                &keys,
            )?);
        }
        Ok(())
    }
    fn keyboard(&self, modifiers: u8, keys: &[u8]) -> Result<(), String> {
        self.report(self.keyboard_report(modifiers, keys)?)
    }
    fn tap(&self, modifier: u8, keys: &[u8]) -> Result<(), String> {
        self.keyboard(modifier, keys)?;
        self.keyboard(0, &[])
    }
    fn mouse(&self, extra: u8, x: i8, y: i8, wheel: i8) -> Result<(), String> {
        let (_, _, buttons) = held_state(&self.held, self.snapshot)?;
        self.report(
            json!({"kind": "mouse", "buttons": buttons | extra, "x": x, "y": y, "wheel": wheel}),
        )
    }
    fn consumer(&self, usage: u16) -> Result<(), String> {
        self.report(json!({"kind": "consumer", "usage": usage}))
    }
    fn num_lock(&self) -> Result<(), String> {
        let led = self.core.leds()?;
        if led["known"] != true {
            return Err("NumLock LED state is unknown".into());
        }
        if led["num_lock"] == false {
            self.tap(0, &[0x53])?;
            let until = Instant::now() + Duration::from_secs(2);
            while self.core.leds()?["num_lock"] != true {
                if Instant::now() >= until {
                    return Err("host did not acknowledge NumLock".into());
                }
                self.task.delay(10)?;
            }
        }
        Ok(())
    }
    fn alt_char(&self, value: &str) -> Result<(), String> {
        self.keyboard(4, &[])?;
        for digit in value.bytes() {
            let key = if digit == b'0' {
                0x62
            } else {
                0x59 + digit - b'1'
            };
            self.keyboard(4, &[key])?;
            self.keyboard(4, &[])?;
        }
        self.keyboard(0, &[])
    }
    fn execute(&mut self, line: &Line) -> Result<(), String> {
        self.task.check()?;
        let mut extra_delay = 0;
        match &line.operation {
            Command::Empty => return Ok(()),
            Command::Rem | Command::Identity(_) | Command::Repeat(_) => {}
            Command::Delay(delay) => extra_delay = *delay,
            Command::DefaultDelay(delay) => self.default_delay = *delay,
            Command::StringDelay(delay) => self.string_delay = *delay,
            Command::DefaultStringDelay(delay) => self.default_string_delay = *delay,
            Command::Hold(item) | Command::Release(item) => {
                change_hold(
                    &mut self.held,
                    item,
                    matches!(&line.operation, Command::Hold(_)),
                )?;
                match item {
                    Held::Mouse(_) => self.mouse(0, 0, 0, 0)?,
                    Held::Key(_) => self.keyboard(0, &[])?,
                }
            }
            Command::Chord(modifiers, key) => {
                let led = self.core.leds()?;
                let (mapped, keys) = key
                    .as_ref()
                    .map(|key| key_report(key, self.snapshot, led["caps_lock"] == true))
                    .transpose()?
                    .unwrap_or((0, vec![]));
                self.tap(modifiers | mapped, &keys)?;
            }
            Command::String(text, newline) => {
                let char_delay = if self.string_delay > 0 {
                    self.string_delay
                } else {
                    self.default_string_delay
                };
                let caps = self.core.leds()?["caps_lock"] == true;
                let chars = text.chars().chain(if *newline { Some('\n') } else { None });
                if char_delay == 0 {
                    let mut batch = Vec::new();
                    for c in chars {
                        self.append_character(&mut batch, c, caps)?;
                    }
                    self.core.post_reports(self.lease, &batch, 2)?;
                } else {
                    self.task.delay(self.default_delay)?;
                    for c in chars {
                        let mut batch = Vec::new();
                        self.append_character(&mut batch, c, caps)?;
                        for report in batch {
                            self.report(report)?;
                        }
                        self.task.delay(char_delay)?;
                    }
                    self.string_delay = 0;
                    return Ok(());
                }
                self.string_delay = 0;
            }
            Command::AltChar(value) => {
                self.num_lock()?;
                self.alt_char(value)?
            }
            Command::AltString(value) => {
                self.num_lock()?;
                for byte in value.bytes().filter(|byte| (32..=126).contains(byte)) {
                    self.alt_char(&byte.to_string())?
                }
            }
            Command::SysRq(key) => {
                let (modifier, mut keys) = key_report(key, self.snapshot, false)?;
                self.keyboard(4, &[0x46])?;
                keys.push(0x46);
                self.keyboard(4 | modifier, &keys)?;
                self.keyboard(0, &[])?;
            }
            Command::Consumer(usage) => {
                self.consumer(*usage)?;
                self.consumer(0)?
            }
            Command::Globe(key) => {
                let (modifier, keys) = key_report(key, self.snapshot, false)?;
                self.consumer(0x29d)?;
                self.tap(modifier, &keys)?;
                self.consumer(0)?;
            }
            Command::Wait => return self.task.wait_for_user(line.number),
            Command::MouseClick(button) => {
                self.mouse(*button, 0, 0, 0)?;
                self.mouse(0, 0, 0, 0)?
            }
            Command::MouseMove(x, y) => self.mouse(0, *x, *y, 0)?,
            Command::MouseScroll(wheel) => self.mouse(0, 0, 0, *wheel)?,
            Command::HidKeyboard(modifiers, keys) => {
                self.report(json!({"kind": "keyboard", "modifiers": modifiers, "keys": keys}))?
            }
            Command::HidMouse(buttons, x, y, wheel) => self.report(
                json!({"kind": "mouse", "buttons": buttons, "x": x, "y": y, "wheel": wheel}),
            )?,
            Command::HidAbsolute(buttons, x, y) => {
                self.report(json!({"kind": "absolute-mouse", "buttons": buttons, "x": x, "y": y}))?
            }
        }
        self.task
            .delay(self.default_delay.saturating_add(extra_delay))
    }
}

pub fn run(core: Core, script: Script, snapshot: Value, task: Arc<Task>) {
    let Some(lease) = snapshot["lease"].as_str().map(str::to_owned) else {
        let _ = task.update(0, "failed", "Core did not grant a lease");
        return;
    };
    let live = Arc::new(AtomicBool::new(true));
    let heartbeat_live = live.clone();
    let heartbeat_core = core.clone();
    let heartbeat_lease = lease.clone();
    let heartbeat_task = task.clone();
    let heartbeat = std::thread::spawn(move || {
        while heartbeat_live.load(Ordering::Acquire) {
            if let Err(error) = heartbeat_core.post("heartbeat", &json!({"lease": heartbeat_lease}))
            {
                heartbeat_task.cancel(&format!("HID lease lost: {error}"));
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
    });
    let mut executor = Executor {
        core: &core,
        task: &task,
        snapshot: &snapshot,
        lease: &lease,
        held: Vec::new(),
        default_delay: 0,
        string_delay: 0,
        default_string_delay: 0,
    };
    let mut previous: Option<&Line> = None;
    let mut source_line: Option<&Line> = None;
    let mut repeat = 0u32;
    let mut index = 0;
    let mut current_line = 0;
    let mut last_persist = Instant::now() - Duration::from_secs(1);
    let result = (|| -> Result<(), String> {
        while index < script.lines.len() || repeat > 0 {
            let line = if repeat > 0 {
                repeat -= 1;
                previous.ok_or("REPEAT has no previous line")?
            } else {
                previous = source_line;
                let line = &script.lines[index];
                index += 1;
                source_line = Some(line);
                line
            };
            current_line = line.number;
            if last_persist.elapsed() >= Duration::from_millis(100) {
                task.update(current_line, "running", "")?;
                last_persist = Instant::now();
            } else {
                task.data
                    .lock()
                    .map_err(|_| "run state poisoned")?
                    .status
                    .current_line = current_line;
            }
            if let Command::Repeat(count) = &line.operation {
                previous.ok_or("REPEAT has no previous line")?;
                repeat = *count;
            }
            executor.execute(line).map_err(|error| {
                format!(
                    "{}: line {} · {}: {error}",
                    task.status().filename,
                    line.number,
                    line.command
                )
            })?;
        }
        Ok(())
    })();
    live.store(false, Ordering::Release);
    let _ = heartbeat.join();
    let released = core.post("release", &json!({"lease": lease}));
    let cancelled = task.data.lock().expect("run state").cancelled.clone();
    let (state, error) = match (result, released, cancelled) {
        (_, Err(error), _) => ("failed", format!("HID release failed: {error}")),
        (_, _, Some(reason)) if reason == "cancelled by user" => ("cancelled", String::new()),
        (Err(error), _, _) => ("failed", error),
        _ => ("completed", String::new()),
    };
    let _ = task.update(current_line, state, &error);
}
