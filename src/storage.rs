use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

pub const MAX_BYTES: usize = 256 * 1024;
pub const MAX_SCRIPTS: usize = 128;
pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn data_dir() -> Result<PathBuf, String> {
    let value =
        std::env::var("ONEKVM_EXTENSION_DATA").map_err(|_| "ONEKVM_EXTENSION_DATA is required")?;
    if value.is_empty() || !Path::new(&value).is_absolute() {
        return Err("invalid extension data directory".into());
    }
    Ok(PathBuf::from(value))
}
pub fn socket_path() -> Result<PathBuf, String> {
    let value = std::env::var("ONEKVM_EXTENSION_SOCKET")
        .map_err(|_| "ONEKVM_EXTENSION_SOCKET is required")?;
    if value.is_empty() || !Path::new(&value).is_absolute() {
        return Err("invalid extension socket directory".into());
    }
    fs::create_dir_all(&value).map_err(|e| e.to_string())?;
    Ok(Path::new(&value).join("macro.sock"))
}
pub fn atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path.parent().ok_or("file parent is required")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let tmp = parent.join(format!(
        ".{}.{}-{}.tmp",
        path.file_name()
            .ok_or("filename is required")?
            .to_string_lossy(),
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos()
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    let result = (|| {
        file.write_all(bytes).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        fs::rename(&tmp, path).map_err(|e| e.to_string())?;
        File::open(parent)
            .and_then(|file| file.sync_all())
            .map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub struct Lock(File);
impl Lock {
    pub fn acquire(root: &Path) -> Result<Self, String> {
        fs::create_dir_all(root).map_err(|e| e.to_string())?;
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(root.join(".lock"))
            .map_err(|e| e.to_string())?;
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(Self(file))
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            libc::flock(self.0.as_raw_fd(), libc::LOCK_UN);
        }
    }
}
#[derive(Clone, Deserialize, Serialize)]
pub struct ScriptFile {
    pub id: String,
    pub filename: String,
    pub hash: String,
    pub bytes: usize,
}
fn safe_id(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
fn filename(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name.to_ascii_lowercase().ends_with(".txt")
        && !name
            .chars()
            .any(|c| c == '/' || c == '\\' || c.is_control())
}
fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>, String> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .map_err(|e| e.to_string())?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("storage entry must be a regular file".into());
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > limit {
        return Err("stored file exceeds size limit".into());
    }
    Ok(bytes)
}
fn regular(path: &Path) -> Result<(), String> {
    if fs::symlink_metadata(path)
        .map_err(|e| e.to_string())?
        .file_type()
        .is_file()
    {
        Ok(())
    } else {
        Err("script storage must contain regular files".into())
    }
}
pub fn list(root: &Path) -> Result<Vec<ScriptFile>, String> {
    let directory = root.join("scripts");
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    if !fs::symlink_metadata(&directory)
        .map_err(|e| e.to_string())?
        .is_dir()
    {
        return Err("scripts must be a real directory".into());
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(&directory).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(id) = name.strip_suffix(".json").filter(|id| safe_id(id)) else {
            continue;
        };
        regular(&entry.path())?;
        let meta: ScriptFile = serde_json::from_slice(&read_bounded(&entry.path(), 4096)?)
            .map_err(|e| e.to_string())?;
        if meta.id != id
            || !safe_id(&meta.hash)
            || !filename(&meta.filename)
            || meta.bytes > MAX_BYTES
        {
            return Err("invalid script metadata".into());
        }
        files.push(meta);
        if files.len() > MAX_SCRIPTS {
            return Err("too many stored scripts".into());
        }
    }
    files.sort_by(|a, b| a.filename.cmp(&b.filename));
    Ok(files)
}
pub fn read(
    root: &Path,
    id: &str,
    expected_hash: Option<&str>,
) -> Result<(ScriptFile, Vec<u8>), String> {
    if !safe_id(id) {
        return Err("invalid internal script ID".into());
    }
    let meta = list(root)?
        .into_iter()
        .find(|file| file.id == id)
        .ok_or("script not found")?;
    if expected_hash.is_some_and(|hash| hash != meta.hash) {
        return Err("script was replaced; refresh the list before running".into());
    }
    let path = root.join("scripts").join(format!("{id}-{}.txt", meta.hash));
    regular(&path)?;
    let bytes = read_bounded(&path, MAX_BYTES)?;
    if bytes.len() != meta.bytes || digest(&bytes) != meta.hash {
        return Err("script content does not match its metadata".into());
    }
    Ok((meta, bytes))
}
pub fn import(root: &Path, name: &str, bytes: &[u8], replace: bool) -> Result<ScriptFile, String> {
    if !filename(name) {
        return Err("filename must be a plain .txt name with at most 255 bytes".into());
    }
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return Err("script must contain 1 to 262144 bytes".into());
    }
    crate::parser::parse(name, bytes)?;
    let files = list(root)?;
    let id = digest(name.as_bytes());
    let previous = files.iter().find(|file| file.id == id);
    if previous.is_some() && !replace {
        return Err("a script with this filename exists; choose Replace explicitly".into());
    }
    if previous.is_none() && files.len() >= MAX_SCRIPTS {
        return Err("at most 128 scripts may be stored".into());
    }
    let file = ScriptFile {
        id,
        filename: name.into(),
        hash: digest(bytes),
        bytes: bytes.len(),
    };
    let directory = root.join("scripts");
    atomic(
        &directory.join(format!("{}-{}.txt", file.id, file.hash)),
        bytes,
    )?;
    atomic(
        &directory.join(format!("{}.json", file.id)),
        &serde_json::to_vec(&file).map_err(|e| e.to_string())?,
    )?;
    if let Some(previous) = previous.filter(|p| p.hash != file.hash) {
        let _ = fs::remove_file(directory.join(format!("{}-{}.txt", previous.id, previous.hash)));
    }
    Ok(file)
}
pub fn delete(root: &Path, id: &str) -> Result<(), String> {
    let (meta, _) = read(root, id, None)?;
    let directory = root.join("scripts");
    fs::remove_file(directory.join(format!("{id}.json"))).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(directory.join(format!("{id}-{}.txt", meta.hash)));
    Ok(())
}
