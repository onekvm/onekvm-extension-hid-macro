//! Validate public requests before touching storage, Core or the active runner.
use serde_json::Value;

pub fn validate(method: &str, request: &Value) -> Result<(), String> {
    let (required, optional): (&[&str], &[&str]) = match method {
        "recording_layout" | "list_scripts" | "run_status" => (&[], &[]),
        "import_script" => (&["filename", "content"], &["replace", "expected_hash"]),
        "download_script" | "delete_script" => (&["id"], &[]),
        "validate_script" => (&["id"], &["hash"]),
        "run_script" => (&["id", "hash", "operator_ticket"], &[]),
        "stop_run" | "continue_run" => (&["run_id"], &[]),
        _ => return Err(format!("unknown public method {method:?}")),
    };
    // The host's no-argument UI calls can use null as an empty request.
    if request.is_null() && required.is_empty() && optional.is_empty() {
        return Ok(());
    }
    let object = request.as_object().ok_or("request must be an object")?;
    for name in required {
        if !object.contains_key(*name) {
            return Err(format!("{name} is required"));
        }
    }
    for (name, value) in object {
        if !required.contains(&name.as_str()) && !optional.contains(&name.as_str()) {
            return Err(format!("unknown request field {name}"));
        }
        if name == "replace" {
            if !value.is_boolean() {
                return Err("replace must be a boolean".into());
            }
            continue;
        }
        let text = value
            .as_str()
            .ok_or_else(|| format!("{name} must be a string"))?;
        match name.as_str() {
            "id" | "hash" | "expected_hash" => {
                if text.len() != 64
                    || !text
                        .bytes()
                        .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
                {
                    return Err(format!("{name} must be a lowercase SHA-256 value"));
                }
            }
            "filename" => {
                if text.len() < 5
                    || text.len() > 255
                    || !text.to_ascii_lowercase().ends_with(".txt")
                    || text
                        .chars()
                        .any(|c| c == '/' || c == '\\' || c.is_control())
                {
                    return Err(
                        "filename must be a plain .txt filename of at most 255 bytes".into(),
                    );
                }
            }
            "content" if text.len() > crate::storage::MAX_BYTES * 4 / 3 + 4 => {
                return Err("script exceeds upload size limit".into());
            }
            "run_id" | "operator_ticket" if text.is_empty() || text.len() > 128 => {
                return Err(format!("{name} must contain 1 to 128 bytes"));
            }
            _ => {}
        }
    }
    Ok(())
}
