mod core;
mod engine;
mod parser;
mod requests;
mod storage;
#[cfg(test)]
mod tests;

use crate::engine::{Status, Task};
use base64::Engine;
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn field<'a>(request: &'a Value, name: &str) -> Result<&'a str, String> {
    request[name]
        .as_str()
        .ok_or_else(|| format!("{name} must be a string"))
}
fn load_status(root: &Path) -> Result<Status, String> {
    let path = root.join("last-run.json");
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Status {
            state: "idle".into(),
            ..Status::default()
        }),
        Err(err) => Err(err.to_string()),
    }
}
fn interrupted(root: &Path) -> Result<Status, String> {
    let mut state = load_status(root)?;
    if state.state == "running" || state.state == "waiting-for-user" {
        state.state = "failed".into();
        state.error = "The macro run stopped; this run will not be replayed.".into();
        storage::atomic(
            &root.join("last-run.json"),
            &serde_json::to_vec(&state).map_err(|e| e.to_string())?,
        )?;
    }
    Ok(state)
}
fn queued_recent(root: &Path) -> bool {
    root.join("run-job.json")
        .metadata()
        .and_then(|info| info.modified())
        .ok()
        .and_then(|started| started.elapsed().ok())
        .is_some_and(|elapsed| elapsed < Duration::from_secs(30))
}
fn worker_call(method: &str, request: &Value) -> Result<Value, String> {
    let path = storage::runtime_dir()?.join("macro.sock");
    let deadline = std::time::Instant::now() + Duration::from_secs(1);
    let mut stream = loop {
        match UnixStream::connect(&path) {
            Ok(stream) => break stream,
            Err(error) if std::time::Instant::now() >= deadline => {
                return Err(format!("macro worker unavailable: {error}"))
            }
            Err(_) => std::thread::sleep(Duration::from_millis(25)),
        }
    };
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut stream, &json!({"method": method, "request": request}))
        .map_err(|e| e.to_string())?;
    stream.write_all(b"\n").map_err(|e| e.to_string())?;
    let mut response = String::new();
    BufReader::new(stream)
        .take(1 << 20)
        .read_to_string(&mut response)
        .map_err(|e| e.to_string())?;
    let response: Value = serde_json::from_str(&response).map_err(|e| e.to_string())?;
    if let Some(error) = response["error"].as_str() {
        return Err(error.into());
    }
    Ok(response["result"].clone())
}

fn resolve_worker_status(root: &Path, result: Result<Value, String>) -> Result<Value, String> {
    match result {
        Ok(status) => Ok(status),
        Err(error) => {
            // The runner can finish after the controller's initial status read
            // and close its socket before replying. Its persisted result wins.
            let status = load_status(root)?;
            if status.state != "running" && status.state != "waiting-for-user" {
                return serde_json::to_value(status).map_err(|e| e.to_string());
            }
            if error.starts_with("macro worker unavailable:") {
                return serde_json::to_value(interrupted(root)?).map_err(|e| e.to_string());
            }
            Err(error)
        }
    }
}

fn controller_method(
    root: &Path,
    runtime: &Path,
    method: &str,
    request: &Value,
) -> Result<Value, String> {
    requests::validate(method, request)?;
    match method {
        "recording_layout" => {
            let core = core::Core::new()?;
            let request = json!({"characters": "abcdefghijklmnopqrstuvwxyz0123456789-=[]\\;'`,./", "requirements": []});
            core.post("prepare", &request).or_else(|_| {
                // Named keys remain portable even when this layout cannot map
                // every printable candidate. Other usages retain raw reports.
                core.post("prepare", &json!({"characters": "", "requirements": []}))
            })
        }
        "stop_run" | "continue_run" => worker_call(method, request),
        "run_status" => {
            let _lock = storage::Lock::acquire(runtime)?;
            let status = load_status(runtime)?;
            if status.state != "running" && status.state != "waiting-for-user" {
                return serde_json::to_value(status).map_err(|e| e.to_string());
            }
            if queued_recent(runtime) {
                return serde_json::to_value(status).map_err(|e| e.to_string());
            }
            resolve_worker_status(runtime, worker_call(method, request))
        }
        "list_scripts" => {
            let _lock = storage::Lock::acquire(runtime)?;
            Ok(json!({"scripts": storage::list(root)?, "compatibility": parser::COMPATIBILITY}))
        }
        "import_script" => {
            let name = field(request, "filename")?;
            let encoded = field(request, "content")?;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|_| "invalid script base64")?;
            let replace = request["replace"].as_bool().unwrap_or(false);
            let (file, parsed) = {
                let _lock = storage::Lock::acquire(runtime)?;
                let (prepared, parsed) = storage::prepare_import(
                    root,
                    name,
                    &bytes,
                    replace,
                    request["expected_hash"].as_str(),
                )?;
                (prepared.save_userdata(root, &bytes)?, parsed)
            };
            let checked = core::Core::new()
                .and_then(|core| engine::prepare(&core, &parsed, false, ""))
                .and_then(|snapshot| {
                    engine::validate(&parsed, &snapshot, name)?;
                    Ok(snapshot)
                });
            Ok(
                json!({"script": file, "validation": match checked { Ok(snapshot) => json!({"valid": true, "layout": snapshot["layout"]}), Err(error) => json!({"valid": false, "error": error}) }}),
            )
        }
        "download_script" => {
            let _lock = storage::Lock::acquire(runtime)?;
            let (file, bytes) = storage::read(root, field(request, "id")?, None)?;
            Ok(
                json!({"filename": file.filename, "content": base64::engine::general_purpose::STANDARD.encode(bytes)}),
            )
        }
        "delete_script" => {
            let _lock = storage::Lock::acquire(runtime)?;
            let (file, _) = storage::read(root, field(request, "id")?, None)?;
            storage::write_userdata(|| storage::delete(root, &file))?;
            Ok(json!({"status": "ok"}))
        }
        "validate_script" => {
            let (file, bytes) = {
                let _lock = storage::Lock::acquire(runtime)?;
                storage::read(root, field(request, "id")?, request["hash"].as_str())?
            };
            let script = parser::parse(&file.filename, &bytes)?;
            let snapshot = engine::prepare(&core::Core::new()?, &script, false, "")?;
            engine::validate(&script, &snapshot, &file.filename)?;
            Ok(
                json!({"valid": true, "filename": file.filename, "hash": file.hash, "lines": script.lines.len(), "layout": snapshot["layout"], "mapping_version": snapshot["mapping_version"]}),
            )
        }
        _ => Err(format!("unknown public method {method:?}")),
    }
}

fn queue_run(root: &Path, runtime: &Path, request: &Value) -> Result<Status, String> {
    queue_run_with_core(root, runtime, request, &core::Core::new()?)
}

fn queue_run_with_core(
    root: &Path,
    runtime: &Path,
    request: &Value,
    core: &core::Core,
) -> Result<Status, String> {
    requests::validate("run_script", request)?;
    let _lock = storage::Lock::acquire(runtime)?;
    let mut previous = load_status(runtime)?;
    if (previous.state == "running" || previous.state == "waiting-for-user")
        && !queued_recent(runtime)
        && worker_call("run_status", &Value::Null).is_err()
    {
        previous = interrupted(runtime)?;
    }
    if previous.state == "running" || previous.state == "waiting-for-user" {
        return Err("another macro is running".into());
    }
    let (file, bytes) = storage::read(root, field(request, "id")?, Some(field(request, "hash")?))?;
    let script = parser::parse(&file.filename, &bytes)?;
    let preflight = engine::prepare(core, &script, false, "")?;
    engine::validate(&script, &preflight, &file.filename)?;
    let run_id = format!(
        "{:x}-{:x}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos(),
        std::process::id()
    );
    let status = Status {
        run_id: run_id.clone(),
        filename: file.filename,
        script_id: file.id,
        hash: file.hash,
        state: "running".into(),
        total_lines: script.lines.len(),
        layout: preflight["layout"].as_str().unwrap_or("us").into(),
        ..Status::default()
    };
    storage::atomic(
        &runtime.join("run-job.json"),
        &serde_json::to_vec(&json!({
            "run_id": run_id, "source": base64::engine::general_purpose::STANDARD.encode(bytes),
            "operator_ticket": field(request, "operator_ticket")?,
        }))
        .map_err(|e| e.to_string())?,
    )?;
    if let Err(error) = storage::atomic(
        &runtime.join("last-run.json"),
        &serde_json::to_vec(&status).map_err(|e| e.to_string())?,
    ) {
        let _ = fs::remove_file(runtime.join("run-job.json"));
        return Err(error);
    }
    Ok(status)
}

fn controller(event: Value) -> Result<Value, String> {
    let root = storage::data_dir()?;
    let runtime = storage::runtime_dir()?;
    if event["type"] == "invoke" || event["event"] == "invoke" {
        if event["method"] == "run_script" {
            let status = queue_run(&root, &runtime, &event["request"])?;
            return Ok(json!({"actions": [
                    {"type": "remove", "name": "run"},
                    {"type": "ensure", "name": "run", "command": ["bin/onekvm-extension-hid-macro", "--run-job"], "restart": "no"}
                ], "response": status}));
        }
        let response =
            controller_method(&root, &runtime, field(&event, "method")?, &event["request"])?;
        return Ok(json!({"actions": [], "response": response}));
    }
    if event["enabled"] != true {
        let _lock = storage::Lock::acquire(&runtime)?;
        let _ = worker_call("stop_run", &json!({}));
        let mut state = load_status(&runtime)?;
        if state.state == "running" || state.state == "waiting-for-user" {
            state.state = "cancelled".into();
            state.error = "Extension disabled".into();
            storage::atomic(
                &runtime.join("last-run.json"),
                &serde_json::to_vec(&state).map_err(|e| e.to_string())?,
            )?;
        }
        return Ok(json!({"actions": [{"type": "remove_all"}]}));
    }
    Ok(json!({"actions": []}))
}

fn active(task: &Task) -> bool {
    matches!(task.status().state.as_str(), "running" | "waiting-for-user")
}
fn dispatch_worker(
    root: &Path,
    current: &Arc<Mutex<Option<Arc<Task>>>>,
    method: &str,
    request: &Value,
) -> Result<Value, String> {
    let slot = current.lock().map_err(|_| "worker state poisoned")?;
    match method {
        "run_status" => serde_json::to_value(
            slot.as_ref()
                .map(|task| task.status())
                .unwrap_or(load_status(root)?),
        )
        .map_err(|e| e.to_string()),
        "stop_run" | "continue_run" => {
            let Some(task) = slot.as_ref().filter(|task| active(task)) else {
                return Err("no active macro".into());
            };
            if let Some(expected) = request["run_id"].as_str() {
                if task.status().run_id != expected {
                    return Err("run changed; refresh its status".into());
                }
            }
            if method == "stop_run" {
                task.cancel("cancelled by user");
            } else {
                task.resume()?;
            }
            serde_json::to_value(task.status()).map_err(|e| e.to_string())
        }
        _ => Err("unknown worker method".into()),
    }
}
fn run_job() -> Result<(), String> {
    let root = storage::runtime_dir()?;
    let job_path = root.join("run-job.json");
    let mut bound_socket = None;
    let mut claimed_run_id = None;
    let result = (|| {
        let job: Value = serde_json::from_slice(&fs::read(&job_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        claimed_run_id = Some(field(&job, "run_id")?.to_owned());
        let status = load_status(&root)?;
        if status.state != "running" || status.run_id != field(&job, "run_id")? {
            return Err("queued macro run changed".into());
        }
        let source = base64::engine::general_purpose::STANDARD
            .decode(field(&job, "source")?)
            .map_err(|_| "invalid queued script".to_string())?;
        if source.len() > storage::MAX_BYTES || storage::digest(&source) != status.hash {
            return Err("queued script changed".into());
        }
        let script = parser::parse(&status.filename, &source)?;
        let core = core::Core::new()?;
        let snapshot = engine::prepare(&core, &script, true, field(&job, "operator_ticket")?)?;
        let mut lease = LeaseRelease {
            core: core.clone(),
            lease: snapshot["lease"].clone(),
            active: true,
        };
        if let Err(error) = engine::validate(&script, &snapshot, &status.filename) {
            return Err(error);
        }
        let path = root.join("macro.sock");
        if UnixStream::connect(&path).is_ok() {
            return Err("another macro run is active".into());
        }
        let _ = fs::remove_file(&path);
        let listener = UnixListener::bind(&path).map_err(|e| e.to_string())?;
        bound_socket = Some(path.clone());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map_err(|e| e.to_string())?;
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let current = Arc::new(Mutex::new(None));
        let task = Task::new(root.clone(), status);
        *current.lock().map_err(|_| "run state poisoned")? = Some(task.clone());
        fs::remove_file(&job_path).map_err(|e| e.to_string())?;
        let running = task.clone();
        let executor = std::thread::spawn(move || engine::run(core, script, snapshot, running));
        lease.active = false;
        let connections = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let served = (|| -> Result<(), String> {
            while active(&task) || connections.load(std::sync::atomic::Ordering::Acquire) != 0 {
                let (mut stream, _) = match listener.accept() {
                    Ok(pair) => pair,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(25));
                        continue;
                    }
                    Err(error) => return Err(error.to_string()),
                };
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .map_err(|e| e.to_string())?;
                stream
                    .set_write_timeout(Some(Duration::from_secs(3)))
                    .map_err(|e| e.to_string())?;
                use std::sync::atomic::Ordering;
                if connections.fetch_add(1, Ordering::AcqRel) >= 12 {
                    connections.fetch_sub(1, Ordering::AcqRel);
                    continue;
                }
                let connections = connections.clone();
                let current = current.clone();
                let root = root.clone();
                std::thread::spawn(move || {
                    let result = (|| {
                        let mut line = String::new();
                        BufReader::new(stream.try_clone().map_err(|e| e.to_string())?)
                            .take(1 << 20)
                            .read_line(&mut line)
                            .map_err(|e| e.to_string())?;
                        let request: Value =
                            serde_json::from_str(&line).map_err(|e| e.to_string())?;
                        dispatch_worker(
                            &root,
                            &current,
                            field(&request, "method")?,
                            &request["request"],
                        )
                    })();
                    let response = match result {
                        Ok(value) => json!({"result": value}),
                        Err(error) => json!({"error": error}),
                    };
                    let _ = serde_json::to_writer(&mut stream, &response);
                    let _ = stream.write_all(b"\n");
                    connections.fetch_sub(1, Ordering::AcqRel);
                });
            }
            Ok(())
        })();
        if let Err(error) = &served {
            task.cancel(error);
        }
        let _ = executor.join();
        let _ = fs::remove_file(path);
        bound_socket = None;
        served
    })();
    if let Some(path) = bound_socket {
        let _ = fs::remove_file(path);
    }
    if let Err(error) = &result {
        if let Ok(mut status) = load_status(&root) {
            if claimed_run_id.as_deref() == Some(status.run_id.as_str())
                && (status.state == "running" || status.state == "waiting-for-user")
            {
                status.state = "failed".into();
                status.error = error.clone();
                let _ = storage::atomic(
                    &root.join("last-run.json"),
                    &serde_json::to_vec(&status).unwrap_or_default(),
                );
            }
        }
        if let (Some(claimed), Ok(contents)) = (&claimed_run_id, fs::read(&job_path)) {
            if serde_json::from_slice::<Value>(&contents)
                .ok()
                .and_then(|job| job["run_id"].as_str().map(str::to_owned))
                .as_ref()
                == Some(claimed)
            {
                let _ = fs::remove_file(&job_path);
            }
        }
    }
    result
}

struct LeaseRelease {
    core: core::Core,
    lease: Value,
    active: bool,
}
impl Drop for LeaseRelease {
    fn drop(&mut self) {
        if self.active {
            let _ = self.core.post("release", &json!({"lease": self.lease}));
        }
    }
}
fn main() {
    let argument = std::env::args().nth(1).unwrap_or_default();
    let result = match argument.as_str() {
        "--health" => Ok(()),
        "--run-job" => run_job(),
        "--controller" => (|| {
            let mut data = Vec::new();
            std::io::stdin()
                .take(1 << 20)
                .read_to_end(&mut data)
                .map_err(|e| e.to_string())?;
            let event: Value = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
            let plan = controller(event)?;
            serde_json::to_writer(std::io::stdout(), &plan).map_err(|e| e.to_string())?;
            Ok(())
        })(),
        _ => Err("usage: onekvm-extension-hid-macro --controller|--run-job|--health".into()),
    };
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
