//! Stdio capture for the native Rust reference. Every wire byte is retained.

use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use serde_json::{Value, json};

use crate::files::Result;

fn read_frame(reader: &mut impl BufRead, wire: &mut Vec<u8>) -> Result<Option<Value>> {
    let mut length = None;
    let mut started = false;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 {
            return if started {
                Err("truncated LSP headers".into())
            } else {
                Ok(None)
            };
        }
        started = true;
        wire.extend_from_slice(header.as_bytes());
        if header == "\r\n" {
            break;
        }
        let (name, value) = header
            .trim_end()
            .split_once(':')
            .ok_or("invalid LSP header")?;
        if name.eq_ignore_ascii_case("Content-Length")
            && length.replace(value.trim().parse::<usize>()?).is_some()
        {
            return Err("duplicate Content-Length".into());
        }
    }
    let length = length.ok_or("missing Content-Length")?;
    let start = wire.len();
    wire.resize(start + length, 0);
    reader.read_exact(&mut wire[start..])?;
    Ok(Some(serde_json::from_slice(&wire[start..])?))
}

pub struct Client {
    child: Child,
    input: ChildStdin,
    messages: Receiver<Result<Value>>,
    output: Option<JoinHandle<Result<Vec<u8>>>>,
    errors: Option<JoinHandle<std::io::Result<Vec<u8>>>>,
    pub transcript: Vec<Value>,
    pub statuses: Vec<Value>,
    pub sent: Vec<u8>,
    pub received: Vec<u8>,
    pub stderr: Vec<u8>,
    sequence: u32,
}

impl Client {
    pub fn new(binary: &Path, cwd: &Path) -> Result<Self> {
        let mut child = Command::new(binary)
            .current_dir(cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let input = child.stdin.take().ok_or("missing server stdin")?;
        let output = child.stdout.take().ok_or("missing server stdout")?;
        let mut errors = child.stderr.take().ok_or("missing server stderr")?;
        let (sender, messages) = mpsc::channel();
        let output = thread::spawn(move || {
            let mut reader = BufReader::new(output);
            let mut wire = Vec::new();
            while let Some(message) = read_frame(&mut reader, &mut wire)? {
                if sender.send(Ok(message)).is_err() {
                    break;
                }
            }
            Ok(wire)
        });
        let errors = thread::spawn(move || {
            let mut bytes = Vec::new();
            errors.read_to_end(&mut bytes)?;
            Ok(bytes)
        });
        Ok(Self {
            child,
            input,
            messages,
            output: Some(output),
            errors: Some(errors),
            transcript: Vec::new(),
            statuses: Vec::new(),
            sent: Vec::new(),
            received: Vec::new(),
            stderr: Vec::new(),
            sequence: 0,
        })
    }

    fn send(&mut self, message: Value) -> Result<()> {
        let body = serde_json::to_vec(&message)?;
        let header = format!("Content-Length: {}\r\n\r\n", body.len());
        self.input.write_all(header.as_bytes())?;
        self.input.write_all(&body)?;
        self.input.flush()?;
        self.sent.extend_from_slice(header.as_bytes());
        self.sent.extend_from_slice(&body);
        self.transcript
            .push(json!({ "direction": "client_to_server", "message": message }));
        Ok(())
    }

    pub fn notify(&mut self, method: &str, params: Value) -> Result<()> {
        self.send(json!({ "jsonrpc": "2.0", "method": method, "params": params }))
    }

    fn receive(&mut self, deadline: Instant) -> Result<Value> {
        let message = self
            .messages
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))??;
        self.transcript
            .push(json!({ "direction": "server_to_client", "message": message }));
        if matches!(
            message["method"].as_str(),
            Some("experimental/serverStatus" | "rust-analyzer/serverStatus")
        ) {
            self.statuses.push(message["params"].clone());
        }
        if message.get("method").is_some() && message.get("id").is_some() {
            if message["method"] == "workspace/configuration" {
                return Err("server requested unnegotiated configuration".into());
            }
            self.send(json!({ "jsonrpc": "2.0", "id": message["id"], "result": null }))?;
        }
        Ok(message)
    }

    pub fn request(&mut self, method: &str, params: Value) -> Result<Value> {
        self.sequence += 1;
        let id = self.sequence;
        self.send(json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let message = self.receive(deadline)?;
            if message["id"] == id && message.get("method").is_none() {
                if message.get("error").is_some() {
                    return Err(format!("{method}: {}", message["error"]).into());
                }
                return Ok(message["result"].clone());
            }
        }
    }

    pub fn ready(&mut self) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(60);
        while self
            .statuses
            .last()
            .is_none_or(|status| status["quiescent"] != true)
        {
            self.receive(deadline)?;
        }
        if self
            .statuses
            .last()
            .is_none_or(|status| status["health"] != "ok")
        {
            return Err("unhealthy reference workspace".into());
        }
        Ok(())
    }

    pub fn close(&mut self) -> Result<()> {
        self.request("shutdown", Value::Null)?;
        self.notify("exit", Value::Null)?;
        let deadline = Instant::now() + Duration::from_secs(10);
        let status = loop {
            if let Some(status) = self.child.try_wait()? {
                break status;
            }
            if Instant::now() >= deadline {
                return Err("server did not exit after shutdown".into());
            }
            thread::sleep(Duration::from_millis(10));
        };
        if !status.success() {
            return Err(format!("server exited with {status}").into());
        }
        self.received = self
            .output
            .take()
            .ok_or("reader already joined")?
            .join()
            .map_err(|_| "server reader panicked")??;
        self.stderr = self
            .errors
            .take()
            .ok_or("stderr already joined")?
            .join()
            .map_err(|_| "stderr reader panicked")??;
        Ok(())
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn retains_complete_wire_frames_over_fragmented_reads() {
        let body = r#"{"jsonrpc":"2.0","id":1,"result":"名称😀"}"#;
        let frame = format!("Content-Length: {}\r\n\r\n{body}", body.len());
        let input = format!("{frame}{frame}");
        let mut reader = BufReader::with_capacity(1, Cursor::new(input.as_bytes()));
        let mut wire = Vec::new();
        for _ in 0..2 {
            assert_eq!(
                read_frame(&mut reader, &mut wire).unwrap().unwrap()["result"],
                "名称😀"
            );
        }
        assert!(read_frame(&mut reader, &mut wire).unwrap().is_none());
        assert_eq!(wire, input.as_bytes());
    }

    #[test]
    fn rejects_ambiguous_lengths_and_partial_frames() {
        for input in [
            "Content-Length: 2\r\nContent-Length: 2\r\n\r\n{}",
            "Content-Length: 3\r\n\r\n{}",
            "Content-Length:",
        ] {
            assert!(read_frame(&mut Cursor::new(input), &mut Vec::new()).is_err());
        }
    }
}
