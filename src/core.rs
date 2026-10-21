use serde_json::Value;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

#[derive(Clone)]
pub struct Core {
    id: String,
    credential: String,
    #[cfg(test)]
    socket: Option<std::path::PathBuf>,
}
impl Core {
    pub fn new() -> Result<Self, String> {
        let id =
            std::env::var("ONEKVM_EXTENSION_ID").map_err(|_| "ONEKVM_EXTENSION_ID is required")?;
        let directory = std::env::var("CREDENTIALS_DIRECTORY")
            .map_err(|_| "CREDENTIALS_DIRECTORY is required")?;
        let credential =
            std::fs::read_to_string(std::path::Path::new(&directory).join("onekvm-token"))
                .map_err(|e| format!("read Core credential: {e}"))?
                .trim()
                .to_owned();
        if credential.len() != 64 || !credential.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("invalid Core credential".into());
        }
        Ok(Self {
            id,
            credential,
            #[cfg(test)]
            socket: None,
        })
    }
    #[cfg(test)]
    pub(crate) fn for_test(socket: std::path::PathBuf) -> Self {
        Self {
            id: "hid-macro".into(),
            credential: "0".repeat(64),
            socket: Some(socket),
        }
    }
    pub fn request(&self, method: &str, endpoint: &str, value: &Value) -> Result<Value, String> {
        #[cfg(test)]
        let path = self
            .socket
            .as_deref()
            .unwrap_or(std::path::Path::new("/run/onekvm/extension-control.sock"));
        #[cfg(not(test))]
        let path = "/run/onekvm/extension-control.sock";
        let mut socket = UnixStream::connect(path).map_err(|e| format!("connect Core: {e}"))?;
        let timeout = if endpoint.ends_with("/acquire") {
            15
        } else {
            3
        };
        socket
            .set_read_timeout(Some(Duration::from_secs(timeout)))
            .map_err(|e| e.to_string())?;
        socket
            .set_write_timeout(Some(Duration::from_secs(timeout)))
            .map_err(|e| e.to_string())?;
        let body = serde_json::to_vec(value).map_err(|e| e.to_string())?;
        write!(socket, "{method} {endpoint} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\nX-OneKVM-Extension: {}\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n", self.id, self.credential, body.len()).map_err(|e| e.to_string())?;
        socket.write_all(&body).map_err(|e| e.to_string())?;
        let mut response = Vec::new();
        socket
            .take(2 << 20)
            .read_to_end(&mut response)
            .map_err(|e| format!("read Core response: {e}"))?;
        let split = response
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .ok_or("invalid Core HTTP response")?;
        let head = std::str::from_utf8(&response[..split]).map_err(|_| "invalid Core headers")?;
        let status = head
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse::<u16>().ok())
            .ok_or("invalid Core response status")?;
        let result: Value = serde_json::from_slice(&response[split + 4..])
            .map_err(|e| format!("decode Core response: {e}"))?;
        if !(200..300).contains(&status) {
            return Err(result["error"]
                .as_str()
                .unwrap_or("Core request failed")
                .into());
        }
        Ok(result)
    }
    pub fn post(&self, action: &str, value: &Value) -> Result<Value, String> {
        self.request("POST", &format!("/api/hid/macro/{action}"), value)
    }
    pub fn post_reports(&self, lease: &str, reports: &[Value], gap_ms: u64) -> Result<(), String> {
        for chunk in reports.chunks(256) {
            if chunk.is_empty() {
                continue;
            }
            self.post(
                "reports",
                &serde_json::json!({"lease": lease, "reports": chunk, "gap_ms": gap_ms}),
            )?;
        }
        Ok(())
    }
    pub fn leds(&self) -> Result<Value, String> {
        self.request("GET", "/api/hid/macro/leds", &Value::Null)
    }
}
