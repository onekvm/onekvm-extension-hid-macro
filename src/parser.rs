//! Flipper Zero BadUSB baseline: 7f0b6e1c14431708cfde75ae1ba13df59e868041.
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub const COMPATIBILITY: &str = "flipper-7f0b6e1c-v1";
#[derive(Debug, Clone, Deserialize, Serialize)]
pub enum Key {
    Usage(u8),
    Character(char),
    Modifier(u8),
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub enum Held {
    Key(Key),
    Mouse(u8),
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub enum Command {
    Empty,
    Rem,
    Identity(Value),
    Delay(u32),
    DefaultDelay(u32),
    StringDelay(u32),
    DefaultStringDelay(u32),
    String(String, bool),
    Repeat(u32),
    Chord(u8, Option<Key>),
    Hold(Held),
    Release(Held),
    AltChar(String),
    AltString(String),
    SysRq(Key),
    Consumer(u16),
    Globe(Key),
    Wait,
    MouseClick(u8),
    MouseMove(i8, i8),
    MouseScroll(i8),
    HidKeyboard(u8, Vec<u8>),
    HidMouse(u8, i8, i8, i8),
    HidAbsolute(u8, u16, u16),
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Line {
    pub number: usize,
    pub command: String,
    pub operation: Command,
}
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Script {
    pub filename: String,
    pub lines: Vec<Line>,
    pub characters: String,
    pub requirements: Vec<String>,
    pub identity: Option<Value>,
}

fn modifier(name: &str) -> Option<u8> {
    match name {
        "CTRL" | "CONTROL" => Some(1),
        "SHIFT" => Some(2),
        "ALT" => Some(4),
        "GUI" | "WINDOWS" => Some(8),
        _ => None,
    }
}
fn key(name: &str, accept_modifier: bool) -> Result<Key, String> {
    if accept_modifier {
        if let Some(value) = modifier(name) {
            return Ok(Key::Modifier(value));
        }
    }
    let usage = match name {
        "ENTER" => 0x28,
        "ESC" | "ESCAPE" => 0x29,
        "BACKSPACE" => 0x2a,
        "TAB" => 0x2b,
        "SPACE" => 0x2c,
        "CAPSLOCK" => 0x39,
        "PRINTSCREEN" => 0x46,
        "SCROLLLOCK" => 0x47,
        "BREAK" | "PAUSE" => 0x48,
        "INSERT" => 0x49,
        "HOME" => 0x4a,
        "PAGEUP" => 0x4b,
        "DELETE" => 0x4c,
        "END" => 0x4d,
        "PAGEDOWN" => 0x4e,
        "RIGHT" | "RIGHTARROW" => 0x4f,
        "LEFT" | "LEFTARROW" => 0x50,
        "DOWN" | "DOWNARROW" => 0x51,
        "UP" | "UPARROW" => 0x52,
        "NUMLOCK" => 0x53,
        "MENU" | "APP" => 0x65,
        _ => {
            if let Some(n) = name
                .strip_prefix('F')
                .and_then(|value| value.parse::<u8>().ok())
                .filter(|n| (1..=24).contains(n))
            {
                return Ok(Key::Usage(if n <= 12 { 0x39 + n } else { 0x5b + n }));
            }
            let mut chars = name.chars();
            let c = chars.next().ok_or("key is required")?;
            if chars.next().is_some() {
                return Err(format!("unknown key {name:?}"));
            }
            return Ok(Key::Character(c));
        }
    };
    Ok(Key::Usage(usage))
}
fn mouse(name: &str) -> Option<u8> {
    match name {
        "LEFTCLICK" | "LEFT_CLICK" => Some(1),
        "RIGHTCLICK" | "RIGHT_CLICK" => Some(2),
        "MIDDLECLICK" | "MIDDLE_CLICK" | "WHEELCLICK" | "WHEEL_CLICK" => Some(4),
        _ => None,
    }
}
fn held(name: &str) -> Result<Held, String> {
    if let Some(button) = mouse(name) {
        Ok(Held::Mouse(button))
    } else {
        key(name, true).map(Held::Key)
    }
}
fn unsigned(value: &str, positive: bool) -> Result<u32, String> {
    let value = value.trim();
    if value.is_empty() || !value.bytes().all(|c| c.is_ascii_digit()) {
        return Err("expected an unsigned millisecond value or count".into());
    }
    let n: u32 = value.parse().map_err(|_| "number exceeds 32 bit range")?;
    // The baseline returns signed delays and reserves negative values for state.
    if n > i32::MAX as u32 || (positive && n == 0) {
        return Err("number is outside the supported range".into());
    }
    Ok(n)
}

fn report_values<T: std::str::FromStr>(
    parameters: &str,
    min: usize,
    max: usize,
) -> Result<Vec<T>, String> {
    let values: Vec<_> = parameters
        .split_whitespace()
        .map(|part| part.parse::<T>())
        .collect();
    if values.len() < min || values.len() > max || values.iter().any(Result::is_err) {
        return Err("invalid HID report values".into());
    }
    values
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "invalid HID report values".into())
}
fn consumer(name: &str) -> Result<u16, String> {
    Ok(match name {
        "POWER" => 0x30,
        "REBOOT" => 0x31,
        "SLEEP" => 0x32,
        "LOGOFF" => 0x19c,
        "EXIT" => 0x204,
        "HOME" => 0x223,
        "BACK" => 0x224,
        "FORWARD" => 0x225,
        "REFRESH" => 0x227,
        "SNAPSHOT" => 0x65,
        "PLAY" => 0xb0,
        "PAUSE" => 0xb1,
        "PLAY_PAUSE" => 0xcd,
        "NEXT_TRACK" => 0xb5,
        "PREV_TRACK" => 0xb6,
        "STOP" => 0xb7,
        "EJECT" => 0xb8,
        "MUTE" => 0xe2,
        "VOLUME_UP" => 0xe9,
        "VOLUME_DOWN" => 0xea,
        "FN" => 0x29d,
        "BRIGHT_UP" => 0x6f,
        "BRIGHT_DOWN" => 0x70,
        _ => return Err(format!("unknown MEDIA key {name:?}")),
    })
}
fn identity(parameters: &str) -> Result<Value, String> {
    let (ids, names) = parameters
        .trim()
        .split_once(char::is_whitespace)
        .unwrap_or((parameters.trim(), ""));
    let (vid, pid) = ids
        .split_once(':')
        .ok_or("ID requires hexadecimal VID:PID")?;
    let hex = |value: &str| {
        if value.is_empty() || value.len() > 4 || !value.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("ID requires one to four hex digits per ID");
        }
        u16::from_str_radix(value, 16).map_err(|_| "invalid USB ID")
    };
    let mut value = json!({"vendor_id": hex(vid)?, "product_id": hex(pid)?});
    if !names.trim().is_empty() {
        let (manufacturer, product) = names
            .trim_start()
            .split_once(':')
            .ok_or("ID names require Manufacturer:Product")?;
        if manufacturer.chars().count() > 126
            || product.chars().count() > 126
            || manufacturer
                .chars()
                .chain(product.chars())
                .any(char::is_control)
        {
            return Err("invalid USB identity text".into());
        }
        value["manufacturer"] = json!(manufacturer);
        value["product"] = json!(product);
    }
    Ok(value)
}

fn operation(command: &str, parameters: &str, whole: &str) -> Result<Command, String> {
    let argument = parameters.trim();
    Ok(match command {
        "REM" => Command::Rem,
        "ID" => Command::Identity(identity(parameters)?),
        "DELAY" => Command::Delay(unsigned(argument, true)?),
        "DEFAULT_DELAY" | "DEFAULTDELAY" => Command::DefaultDelay(unsigned(argument, false)?),
        "STRING_DELAY" | "STRINGDELAY" => Command::StringDelay(unsigned(argument, false)?),
        "DEFAULT_STRING_DELAY" | "DEFAULTSTRINGDELAY" => {
            Command::DefaultStringDelay(unsigned(argument, false)?)
        }
        "STRING" | "STRINGLN" => Command::String(parameters.into(), command == "STRINGLN"),
        "REPEAT" => Command::Repeat(unsigned(argument, true)?),
        "HOLD" => Command::Hold(held(argument)?),
        "RELEASE" => Command::Release(held(argument)?),
        "ALTCHAR" => {
            if argument.is_empty()
                || !argument.bytes().all(|c| c.is_ascii_digit())
                || argument.len() > 255
            {
                return Err("ALTCHAR requires decimal digits".into());
            }
            Command::AltChar(argument.into())
        }
        "ALTSTRING" | "ALTCODE" => Command::AltString(parameters.into()),
        "SYSRQ" => Command::SysRq(key(argument, false)?),
        "MEDIA" => Command::Consumer(consumer(argument)?),
        "GLOBE" => Command::Globe(key(argument, false)?),
        "WAIT_FOR_BUTTON_PRESS" => {
            if !argument.is_empty() {
                return Err("WAIT_FOR_BUTTON_PRESS takes no parameters".into());
            }
            Command::Wait
        }
        "MOUSEMOVE" | "MOUSE_MOVE" => {
            let values: Vec<_> = argument.split_whitespace().collect();
            if values.len() != 2 {
                return Err("MOUSEMOVE requires x y".into());
            }
            // Official int32 parser narrows to int8 at the HID boundary.
            Command::MouseMove(
                values[0].parse::<i32>().map_err(|_| "invalid x")? as i8,
                values[1].parse::<i32>().map_err(|_| "invalid y")? as i8,
            )
        }
        "MOUSESCROLL" | "MOUSE_SCROLL" => Command::MouseScroll(
            argument
                .parse::<i32>()
                .map_err(|_| "invalid scroll distance")? as i8,
        ),
        "HID_KEYBOARD" => {
            let values = report_values::<u8>(argument, 1, 7)?;
            if values[1..].iter().any(|key| *key == 0 || *key > 0x75) {
                return Err("invalid keyboard usage".into());
            }
            Command::HidKeyboard(values[0], values[1..].to_vec())
        }
        "HID_MOUSE" => {
            let values = report_values::<i16>(argument, 4, 4)?;
            if !(0..=31).contains(&values[0])
                || values[1..].iter().any(|v| !(-128..=127).contains(v))
            {
                return Err("invalid relative mouse report".into());
            }
            Command::HidMouse(
                values[0] as u8,
                values[1] as i8,
                values[2] as i8,
                values[3] as i8,
            )
        }
        "MOUSE_MOVE_ABSOLUTE" | "HID_ABSOLUTE" => {
            let values = report_values::<u16>(argument, 3, 3)?;
            if values[0] > 31 || values[1] > 0x7fff || values[2] > 0x7fff {
                return Err("invalid absolute mouse report".into());
            }
            Command::HidAbsolute(values[0] as u8, values[1], values[2])
        }
        _ => {
            if let Some(button) = mouse(command) {
                if !argument.is_empty() {
                    return Err("mouse click takes no parameters".into());
                }
                return Ok(Command::MouseClick(button));
            }
            let mut modifiers = 0;
            let mut rest = whole;
            loop {
                let end = rest.find(['-', ' ', '\t']).unwrap_or(rest.len());
                if let Some(value) = modifier(&rest[..end]) {
                    modifiers |= value;
                    rest = rest[end..].trim_start_matches(['-', ' ', '\t']);
                    if rest.is_empty() {
                        break;
                    }
                } else {
                    break;
                }
            }
            let key = if rest.is_empty() {
                None
            } else {
                Some(key(rest.trim_end(), false)?)
            };
            if modifiers == 0 && key.is_none() {
                return Err("unknown command".into());
            }
            Command::Chord(modifiers, key)
        }
    })
}

pub fn parse(filename: &str, bytes: &[u8]) -> Result<Script, String> {
    let source =
        std::str::from_utf8(bytes).map_err(|_| format!("{filename}: script must be UTF-8 text"))?;
    if source.contains('\0') {
        return Err(format!("{filename}: NUL is forbidden"));
    }
    let mut lines = Vec::new();
    let mut characters = BTreeSet::new();
    let mut requirements = BTreeSet::new();
    let mut usb_identity = None;
    for (index, raw) in source.split_terminator('\n').enumerate() {
        let line = raw
            .strip_suffix('\r')
            .unwrap_or(raw)
            .trim_start_matches([' ', '\t']);
        let (name, parameters) = line
            .find([' ', '\t'])
            .map(|end| (&line[..end], &line[end + 1..]))
            .unwrap_or((line, ""));
        let op = if line.is_empty() {
            Ok(Command::Empty)
        } else {
            operation(name, parameters, line)
        }
        .map_err(|reason| format!("{filename}: line {} · {name}: {reason}", index + 1))?;
        let collect_key = |key: &Key, chars: &mut BTreeSet<char>, needs: &mut BTreeSet<String>| {
            if let Key::Character(c) = key {
                chars.insert(*c);
            }
            if let Key::Usage(code) = key {
                if *code >= 0x68 {
                    needs.insert("extended_keys".into());
                }
            }
        };
        match &op {
            Command::Identity(value) => {
                if index != 0 {
                    return Err(format!(
                        "{filename}: line {} · ID: identity must be on the first line",
                        index + 1
                    ));
                }
                usb_identity = Some(value.clone());
                requirements.insert("identity".into());
            }
            Command::String(text, _) => characters.extend(text.chars()),
            Command::HidKeyboard(_, keys) if keys.iter().any(|key| *key >= 0x68) => {
                requirements.insert("extended_keys".into());
            }
            Command::Chord(_, Some(key))
            | Command::SysRq(key)
            | Command::Globe(key)
            | Command::Hold(Held::Key(key))
            | Command::Release(Held::Key(key)) => {
                collect_key(key, &mut characters, &mut requirements)
            }
            _ => {}
        }
        match &op {
            Command::AltChar(_) | Command::AltString(_) => {
                requirements.insert("leds".into());
            }
            Command::Consumer(_) => {
                requirements.insert("consumer".into());
            }
            Command::Globe(_) => {
                requirements.insert("globe".into());
            }
            Command::MouseClick(_)
            | Command::MouseMove(_, _)
            | Command::MouseScroll(_)
            | Command::HidMouse(_, _, _, _)
            | Command::HidAbsolute(_, _, _)
            | Command::Hold(Held::Mouse(_))
            | Command::Release(Held::Mouse(_)) => {
                requirements.insert("mouse".into());
            }
            _ => {}
        }
        if matches!(&op, Command::HidAbsolute(_, _, _)) {
            requirements.insert("absolute_mouse".into());
        }
        lines.push(Line {
            number: index + 1,
            command: name.into(),
            operation: op,
        });
    }
    if lines.is_empty() {
        return Err(format!("{filename}: script is empty"));
    }
    Ok(Script {
        filename: filename.into(),
        lines,
        characters: characters.into_iter().collect(),
        requirements: requirements.into_iter().collect(),
        identity: usb_identity,
    })
}
