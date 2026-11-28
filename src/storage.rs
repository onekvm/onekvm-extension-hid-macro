use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const MAX_BYTES: usize = 256 * 1024;
pub const MAX_SCRIPTS: usize = 128;
const USERDATA_WRITE_SOCKET: &str = "/run/onekvm/extension-userdata-write.sock";

pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

pub fn data_dir() -> Result<PathBuf, String> {
    directory_env("ONEKVM_EXTENSION_DATA")
}

pub fn runtime_dir() -> Result<PathBuf, String> {
    directory_env("ONEKVM_EXTENSION_SOCKET")
}

fn directory_env(key: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(std::env::var_os(key).ok_or_else(|| format!("{key} is required"))?);
    if !path.is_absolute() {
        return Err(format!("{key} must be an absolute path"));
    }
    Ok(path)
}

pub fn write_userdata<T>(operation: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    fn reply(socket: &mut impl BufRead) -> io::Result<()> {
        let mut line = Vec::new();
        socket.take(256).read_until(b'\n', &mut line)?;
        if line == b"ok\n" {
            return Ok(());
        }
        if line.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "broker closed the connection",
            ));
        }
        Err(io::Error::other(
            String::from_utf8_lossy(&line).trim_end().to_owned(),
        ))
    }

    let mut socket = UnixStream::connect(USERDATA_WRITE_SOCKET)
        .map_err(|err| format!("connect to userdata write service: {err}"))?;
    socket
        .set_read_timeout(Some(Duration::from_secs(16)))
        .map_err(|err| err.to_string())?;
    socket
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|err| err.to_string())?;
    socket
        .write_all(b"W")
        .map_err(|err| format!("request userdata write window: {err}"))?;
    let mut socket = BufReader::new(socket);
    reply(&mut socket).map_err(|err| format!("acquire userdata write window: {err}"))?;

    let result = operation();
    let release = socket
        .get_ref()
        .shutdown(Shutdown::Write)
        .and_then(|()| reply(&mut socket));
    match (result, release) {
        (result, Ok(())) => result,
        (Ok(_), Err(err)) => Err(format!("confirm userdata write: {err}")),
        (Err(error), Err(err)) => Err(format!("{error}. Release userdata write window: {err}")),
    }
}

fn temporary_path(path: &Path) -> PathBuf {
    path.with_extension(format!(
        "{}-{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ))
}

pub fn atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = temporary_path(path);
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    let result = (|| {
        file.write_all(bytes).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        fs::rename(&tmp, path).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub struct Lock(File);
impl Lock {
    pub fn acquire(root: &Path) -> Result<Self, String> {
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
    match fs::symlink_metadata(&directory) {
        Ok(info) if info.is_dir() => (),
        Ok(_) => return Err("scripts must be a real directory".into()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(err) => return Err(err.to_string()),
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
    let bytes = read_content(root, &meta)?;
    Ok((meta, bytes))
}

fn content_path(directory: &Path, meta: &ScriptFile) -> PathBuf {
    directory.join(format!("{}-{}.txt", meta.id, meta.hash))
}

fn read_content(root: &Path, meta: &ScriptFile) -> Result<Vec<u8>, String> {
    let path = content_path(&root.join("scripts"), meta);
    regular(&path)?;
    let bytes = read_bounded(&path, MAX_BYTES)?;
    if bytes.len() != meta.bytes || digest(&bytes) != meta.hash {
        return Err("script content does not match its metadata".into());
    }
    Ok(bytes)
}

pub struct Import {
    file: ScriptFile,
    previous: Option<ScriptFile>,
}

impl Import {
    pub fn save(self, root: &Path, bytes: &[u8]) -> Result<ScriptFile, String> {
        let directory = root.join("scripts");
        fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
        let directory_fd = File::open(&directory).map_err(|e| e.to_string())?;
        let metadata = directory.join(format!("{}.json", self.file.id));
        let encoded = serde_json::to_vec(&self.file).map_err(|e| e.to_string())?;
        let previous = self.previous.as_ref();
        let backup = previous.map(|_| temporary_path(&metadata));
        if let Some(backup) = &backup {
            fs::hard_link(&metadata, backup).map_err(|e| e.to_string())?;
        }
        let content = content_path(&directory, &self.file);
        let same_hash = previous.is_some_and(|script| script.hash == self.file.hash);
        let mut published = false;
        let result = (|| {
            atomic(&content, bytes)?;
            // Make the content durable before publishing metadata that refers to it.
            directory_fd.sync_all().map_err(|e| e.to_string())?;
            atomic(&metadata, &encoded)?;
            published = true;
            directory_fd.sync_all().map_err(|e| e.to_string())
        })();
        if let Err(error) = result {
            if published {
                let restore = match &backup {
                    Some(backup) => fs::rename(backup, &metadata),
                    None => fs::remove_file(&metadata),
                };
                if let Err(restore) = restore.and_then(|()| directory_fd.sync_all()) {
                    return Err(format!("{error}. Restore script metadata: {restore}"));
                }
            }
            if !same_hash {
                cleanup(&content);
            }
            if let Some(backup) = backup {
                cleanup(&backup);
            }
            return Err(error);
        }
        if let Some(backup) = backup {
            cleanup(&backup);
        }
        if let Some(previous) = self.previous.filter(|p| p.hash != self.file.hash) {
            cleanup(&content_path(&directory, &previous));
        }
        Ok(self.file)
    }

    pub fn save_userdata(self, root: &Path, bytes: &[u8]) -> Result<ScriptFile, String> {
        if self.previous.as_ref().is_some_and(|previous| {
            previous.hash == self.file.hash
                && read_content(root, previous).is_ok_and(|old| old == bytes)
        }) {
            return Ok(self.file);
        }
        write_userdata(|| self.save(root, bytes))
    }
}

pub fn prepare_import(
    root: &Path,
    name: &str,
    bytes: &[u8],
    replace: bool,
    expected_hash: Option<&str>,
) -> Result<(Import, crate::parser::Script), String> {
    if !filename(name) {
        return Err("filename must be a plain .txt name with at most 255 bytes".into());
    }
    if bytes.is_empty() || bytes.len() > MAX_BYTES {
        return Err("script must contain 1 to 262144 bytes".into());
    }
    let script = crate::parser::parse(name, bytes)?;
    let files = list(root)?;
    let id = digest(name.as_bytes());
    let stored_count = files.len();
    let previous = files.into_iter().find(|file| file.id == id);
    if let Some(expected) = expected_hash {
        if previous.as_ref().map(|file| file.hash.as_str()) != Some(expected) {
            return Err("script changed while editing; reload before saving".into());
        }
    }
    if previous.is_some() && !replace {
        return Err("a script with this filename exists; choose Replace explicitly".into());
    }
    if previous.is_none() && stored_count >= MAX_SCRIPTS {
        return Err("at most 128 scripts may be stored".into());
    }
    let file = ScriptFile {
        id,
        filename: name.into(),
        hash: digest(bytes),
        bytes: bytes.len(),
    };
    Ok((Import { file, previous }, script))
}

pub fn delete(root: &Path, meta: &ScriptFile) -> Result<(), String> {
    let directory = root.join("scripts");
    let directory_fd = File::open(&directory).map_err(|err| err.to_string())?;
    let metadata = directory.join(format!("{}.json", meta.id));
    let tombstone = temporary_path(&metadata);
    fs::rename(&metadata, &tombstone).map_err(|err| err.to_string())?;
    // A reboot must not expose metadata pointing at content we have removed.
    let result = directory_fd
        .sync_all()
        .and_then(|()| fs::remove_file(content_path(&directory, meta)));
    if let Err(err) = result {
        return match fs::rename(&tombstone, &metadata).and_then(|()| directory_fd.sync_all()) {
            Ok(()) => Err(err.to_string()),
            Err(restore) => Err(format!("{err}. Restore script metadata: {restore}")),
        };
    }
    cleanup(&tombstone);
    Ok(())
}

fn cleanup(path: &Path) {
    if let Err(err) = fs::remove_file(path) {
        if err.kind() != io::ErrorKind::NotFound {
            eprintln!("remove unused script storage entry: {err}");
        }
    }
}
