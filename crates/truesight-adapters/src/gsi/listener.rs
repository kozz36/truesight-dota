//! Loopback-only HTTP listener for Dota 2 GSI with bounded headers, payloads and queue capacity.

use super::payload::parse_gsi_events_from_root;
use super::queue::{BoundedDraftQueue, EventQueueStats};
use super::share::GsiShare;
use crate::json::{JsonVal, parse_json_root};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use truesight_core::ports::{DraftEvent, DraftEventSource, PortError};

/// Maximum accepted GSI HTTP payload size (64 KiB) to enforce memory bounds.
pub const MAX_GSI_PAYLOAD_BYTES: usize = 64 * 1024;
/// Maximum accepted GSI HTTP header section size (8 KiB).
const MAX_GSI_HEADER_BYTES: usize = 8 * 1024;
/// Bounded channel capacity for backpressure (`rust-architect` admission control).
pub const GSI_QUEUE_CAPACITY: usize = 16;

/// Validates that a configured GSI bind address resolves strictly to loopback (`127.0.0.0/8` or `::1`).
pub fn validate_gsi_bind_addr(addr: &str) -> Result<SocketAddr, PortError> {
    let addrs: Vec<SocketAddr> = addr
        .to_socket_addrs()
        .map_err(|e| PortError(format!("Invalid GSI bind address '{addr}': {e}")))?
        .collect();
    if addrs.is_empty() {
        return Err(PortError(format!(
            "Invalid GSI bind address '{addr}': resolved to no addresses"
        )));
    }
    if addrs.iter().any(|sa| !sa.ip().is_loopback()) {
        return Err(PortError(format!(
            "Refusing non-loopback GSI bind address '{addr}'; only 127.0.0.1 / ::1 loopback is permitted"
        )));
    }
    Ok(addrs[0])
}

/// Bounded local HTTP listener for Dota 2 Game State Integration (`127.0.0.1:<port>`).
pub struct BoundedGsiListener {
    queue: Arc<BoundedDraftQueue>,
    share: Arc<GsiShare>,
    shutdown: Arc<AtomicBool>,
    local_addr: SocketAddr,
    worker: Option<JoinHandle<()>>,
}

impl BoundedGsiListener {
    pub fn bind(addr: &str) -> Result<Self, PortError> {
        let sock_addr = validate_gsi_bind_addr(addr)?;
        let listener = TcpListener::bind(sock_addr).map_err(|e| PortError(e.to_string()))?;
        listener
            .set_nonblocking(true)
            .map_err(|e| PortError(e.to_string()))?;
        let local_addr = listener
            .local_addr()
            .map_err(|e| PortError(e.to_string()))?;

        let queue = Arc::new(BoundedDraftQueue::new(GSI_QUEUE_CAPACITY));
        let queue_worker = Arc::clone(&queue);
        let share = Arc::new(GsiShare::default());
        let share_worker = Arc::clone(&share);
        let shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_worker = Arc::clone(&shutdown);

        let worker = thread::Builder::new()
            .name("truesight-gsi-listener".into())
            .spawn(move || run_accept_loop(listener, queue_worker, share_worker, shutdown_worker))
            .map_err(|e| PortError(e.to_string()))?;

        Ok(Self {
            queue,
            share,
            shutdown,
            local_addr,
            worker: Some(worker),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Starts or stops sending redacted payloads to [`SHARE_ENDPOINT`](super::SHARE_ENDPOINT). Off
    /// until called, and stopping also discards what was waiting. Callers need the user's consent.
    pub fn set_sharing(&self, on: bool) {
        self.share.set_enabled(on);
    }

    pub fn queue_stats(&self) -> EventQueueStats {
        self.queue.stats()
    }
}

impl DraftEventSource for BoundedGsiListener {
    type Error = PortError;

    fn poll_events(&mut self) -> Result<Vec<DraftEvent>, Self::Error> {
        Ok(self.queue.drain_and_reconcile_gsi())
    }
}

impl Drop for BoundedGsiListener {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        self.share.set_enabled(false);
        self.queue.close();
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn run_accept_loop(
    listener: TcpListener,
    queue: Arc<BoundedDraftQueue>,
    share: Arc<GsiShare>,
    shutdown: Arc<AtomicBool>,
) {
    while !shutdown.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((stream, _peer)) => {
                handle_gsi_connection(stream, &queue, &share);
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(25));
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

fn handle_gsi_connection(mut stream: TcpStream, queue: &BoundedDraftQueue, share: &GsiShare) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(250)));

    let mut raw_buf = Vec::with_capacity(4096);
    let mut chunk = [0_u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut expected_total: Option<usize> = None;
    let deadline = std::time::Instant::now() + Duration::from_millis(250);

    loop {
        let cap = expected_total.unwrap_or(MAX_GSI_HEADER_BYTES + MAX_GSI_PAYLOAD_BYTES);
        if raw_buf.len() >= cap {
            break;
        }
        let max_read = (cap - raw_buf.len()).min(chunk.len());
        match stream.read(&mut chunk[..max_read]) {
            Ok(0) => break,
            Ok(n) => {
                raw_buf.extend_from_slice(&chunk[..n]);
                if header_end.is_none() {
                    if let Some(end) = find_double_crlf(&raw_buf) {
                        if end > MAX_GSI_HEADER_BYTES {
                            write_http_response(&mut stream, 400, "Bad Request");
                            return;
                        }
                        match validate_http_headers(&raw_buf[..end]) {
                            Ok(content_len) => {
                                header_end = Some(end);
                                expected_total = end.checked_add(content_len);
                                if expected_total.is_none() {
                                    write_http_response(&mut stream, 413, "Payload Too Large");
                                    return;
                                }
                            }
                            Err((status, reason)) => {
                                write_http_response(&mut stream, status, reason);
                                return;
                            }
                        }
                    } else if raw_buf.len() > MAX_GSI_HEADER_BYTES {
                        write_http_response(&mut stream, 400, "Bad Request");
                        return;
                    }
                }
                if let Some(need) = expected_total
                    && raw_buf.len() >= need
                {
                    break;
                }
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(ref e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    && std::time::Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(5));
            }
            Err(_) => break,
        }
    }

    let Some(end) = header_end else {
        if !raw_buf.is_empty() {
            write_http_response(&mut stream, 400, "Bad Request");
        }
        return;
    };
    let need = expected_total.unwrap_or(end);
    if raw_buf.len() < need {
        write_http_response(&mut stream, 400, "Bad Request");
        return;
    }

    let Ok(body) = std::str::from_utf8(&raw_buf[end..need]) else {
        write_http_response(&mut stream, 400, "Bad Request");
        return;
    };
    let Some(root) = parse_json_root(body).filter(|r| matches!(r, JsonVal::Obj(_))) else {
        write_http_response(&mut stream, 400, "Bad Request");
        return;
    };

    if !queue.record_and_push_gsi_events(parse_gsi_events_from_root(&root)) {
        return;
    }
    write_http_response(&mut stream, 200, "OK");
    share.offer(&root);
}

fn validate_http_headers(header_bytes: &[u8]) -> Result<usize, (u16, &'static str)> {
    let headers = std::str::from_utf8(header_bytes).map_err(|_| (400, "Bad Request"))?;
    let mut lines = headers.split("\r\n");
    let req_line = lines.next().ok_or((400, "Bad Request"))?;
    let mut parts = req_line.split_whitespace();
    let method = parts.next().ok_or((400, "Bad Request"))?;
    let target = parts.next().ok_or((400, "Bad Request"))?;
    let version = parts.next().ok_or((400, "Bad Request"))?;
    if parts.next().is_some() || target.is_empty() || !matches!(version, "HTTP/1.0" | "HTTP/1.1") {
        return Err((400, "Bad Request"));
    }
    if method != "POST" {
        return Err((405, "Method Not Allowed"));
    }

    let mut content_len: Option<usize> = None;
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let (name, val) = line.split_once(':').ok_or((400, "Bad Request"))?;
        let lower = name.trim().to_ascii_lowercase();
        if lower == "transfer-encoding" {
            return Err((400, "Bad Request"));
        }
        if lower == "content-length" {
            let parsed = val
                .trim()
                .parse::<usize>()
                .map_err(|_| (400, "Bad Request"))?;
            if parsed > MAX_GSI_PAYLOAD_BYTES {
                return Err((413, "Payload Too Large"));
            }
            if content_len.is_some_and(|prev| prev != parsed) {
                return Err((400, "Bad Request"));
            }
            content_len = Some(parsed);
        }
    }
    content_len.ok_or((411, "Length Required"))
}

fn write_http_response(stream: &mut TcpStream, status: u16, reason: &str) {
    let resp = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reason}",
        reason.len()
    );
    let _ = stream.write_all(resp.as_bytes());
}

fn find_double_crlf(bytes: &[u8]) -> Option<usize> {
    bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|pos| pos + 4)
}
