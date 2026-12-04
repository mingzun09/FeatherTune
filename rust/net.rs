// ============================================================================
//  net.rs —— UNIX socket 控制口 + 127.0.0.1 HTTP 桥
// ============================================================================
#![allow(static_mut_refs)]

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use std::os::unix::net::{UnixListener, UnixStream};

use crate::cmd::{icon_get, run_cmd};
use crate::state::st;
use crate::util::*;

// ------------------------------------------------------------------ poll ----
#[repr(C)]
pub struct PollFd {
    pub fd: i32,
    pub events: i16,
    pub revents: i16,
}

extern "C" {
    fn poll(fds: *mut PollFd, nfds: u64, timeout: i32) -> i32;
    fn umask(mask: u32) -> u32;
    fn geteuid() -> u32;
}

pub const POLLIN: i16 = 1;

pub fn sock_listen() -> Option<UnixListener> {
    let p = st().p.sock.clone();
    let _ = fs::remove_file(&p);
    // Bind under a private umask as well: chmod alone leaves a connect race.
    let old_mask = unsafe { umask(0o077) };
    let result = UnixListener::bind(&p);
    unsafe { umask(old_mask) };
    let l = result.ok()?;
    if fs::set_permissions(&p, fs::Permissions::from_mode(0o600)).is_err() {
        let _ = fs::remove_file(&p);
        return None;
    }
    Some(l)
}

pub fn http_listen() -> Option<TcpListener> {
    // Initialize before exposing HTTP; failure keeps authenticated routes closed.
    let _ = web_token();
    let port = st().http_port;
    match TcpListener::bind(("127.0.0.1", port as u16)) {
        Ok(l) => Some(l),
        Err(e) => {
            st().http_errno = e.raw_os_error().unwrap_or(-1);
            None
        }
    }
}

/// 等可读事件；返回 (unix 可读, http 可读)
pub fn wait_readable(unix: Option<i32>, http: Option<i32>, timeout_ms: i32) -> (bool, bool) {
    let mut fds: Vec<PollFd> = Vec::new();
    if let Some(fd) = unix {
        fds.push(PollFd {
            fd,
            events: POLLIN,
            revents: 0,
        });
    }
    if let Some(fd) = http {
        fds.push(PollFd {
            fd,
            events: POLLIN,
            revents: 0,
        });
    }
    if fds.is_empty() {
        std::thread::sleep(std::time::Duration::from_millis(timeout_ms as u64));
        return (false, false);
    }
    let n = unsafe { poll(fds.as_mut_ptr(), fds.len() as u64, timeout_ms) };
    if n <= 0 {
        return (false, false);
    }
    let mut u = false;
    let mut h = false;
    for f in fds.iter() {
        if f.revents & POLLIN == 0 {
            continue;
        }
        if Some(f.fd) == unix {
            u = true;
        } else {
            h = true;
        }
    }
    (u, h)
}

// ------------------------------------------------------------ unix 协议 ----
pub fn sock_handle(s: UnixStream) {
    let mut s = s;
    if s.set_read_timeout(Some(IO_TIMEOUT)).is_err()
        || s.set_write_timeout(Some(IO_TIMEOUT)).is_err()
    {
        return;
    }
    let mut req = [0u8; 256];
    let n = match s.read(&mut req) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let line = String::from_utf8_lossy(&req[..n]).to_string();
    let cmd = line.lines().next().unwrap_or("").trim().to_string();
    if cmd.is_empty() {
        return;
    }
    let mut out = run_cmd(&cmd);
    if out.is_empty() {
        out = "ok\n".to_string();
    }
    let _ = s.write_all(out.as_bytes());
}

// ------------------------------------------------------------------ http ----
const IO_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_HTTP_HEADER: usize = 8192;
static WEB_TOKEN: OnceLock<Option<String>> = OnceLock::new();

fn load_web_token() -> std::io::Result<String> {
    let path = format!("{}/webui.token", st().p.data);
    // Linux/Android O_NOFOLLOW and O_NONBLOCK: reject symlinks and never block on a FIFO.
    let flags = 0x20000 | 0x800;
    let mut file = match fs::OpenOptions::new().read(true).write(true)
        .create_new(true).mode(0o600).custom_flags(flags).open(&path)
    {
        Ok(mut file) => {
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
            let mut random = [0u8; 32];
            fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
            let token: String = random.iter().map(|b| format!("{:02x}", b)).collect();
            file.write_all(format!("{}\n", token).as_bytes())?;
            file.sync_all()?;
            return Ok(token);
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            fs::OpenOptions::new().read(true).custom_flags(flags).open(&path)?
        }
        Err(e) => return Err(e),
    };
    let metadata = file.metadata()?;
    if !metadata.is_file() || metadata.len() > 128 || metadata.nlink() != 1
        || metadata.uid() != unsafe { geteuid() }
    {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "unsafe token file"));
    }
    file.set_permissions(fs::Permissions::from_mode(0o600))?;
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    let token = text.trim();
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "invalid token"));
    }
    Ok(token.to_string())
}

fn web_token() -> Option<&'static str> {
    WEB_TOKEN.get_or_init(|| match load_web_token() {
        Ok(token) => Some(token),
        Err(_) => {
            logmsg("http: webui.token 不可用，已禁止所有需要认证的接口");
            None
        }
    }).as_deref()
}

fn token_matches(provided: &str) -> bool {
    match web_token() {
        Some(expected) if provided.len() == expected.len() => {
            expected.bytes().zip(provided.bytes()).fold(0u8, |d, (a, b)| d | (a ^ b)) == 0
        }
        _ => false,
    }
}

fn loopback_host(host: &str) -> bool {
    let hostname = if let Some(tail) = host.strip_prefix('[') {
        let end = match tail.find(']') { Some(n) => n, None => return false };
        let suffix = &tail[end + 1..];
        if !suffix.is_empty() && !valid_port(suffix.strip_prefix(':').unwrap_or("")) {
            return false;
        }
        &tail[..end]
    } else {
        let mut parts = host.split(':');
        let name = parts.next().unwrap_or("");
        if let Some(port) = parts.next() {
            if !valid_port(port) || parts.next().is_some() { return false; }
        }
        name
    };
    hostname.eq_ignore_ascii_case("localhost")
        || hostname.parse::<std::net::IpAddr>().map(|ip| ip.is_loopback()).unwrap_or(false)
}

fn valid_port(port: &str) -> bool {
    !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().map(|n| n != 0).unwrap_or(false)
}

fn allowed_origin(origin: &str) -> bool {
    if origin == "null" || origin == "https://mui.kernelsu.org" { return true; }
    origin.strip_prefix("http://").or_else(|| origin.strip_prefix("https://"))
        .map(|host| loopback_host(host)).unwrap_or(false)
}

struct HttpConnection {
    stream: TcpStream,
    cors: String,
    write_deadline: Option<Instant>,
}

impl Write for HttpConnection {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let deadline = *self.write_deadline.get_or_insert_with(|| Instant::now() + IO_TIMEOUT);
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "response timeout"));
        }
        self.stream.set_write_timeout(Some(remaining))?;
        self.stream.write(bytes)
    }
    fn flush(&mut self) -> std::io::Result<()> { self.stream.flush() }
}

fn http_status(s: &mut HttpConnection, status: &str, body: &str, ctype: &str) {
    let hdr = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n\
         {}Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\
         Referrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        status, ctype, body.len(), s.cors
    );
    let _ = s.write_all(hdr.as_bytes());
    let _ = s.write_all(body.as_bytes());
}

fn http_reply(s: &mut HttpConnection, body: &str, ctype: &str) {
    http_status(s, "200 OK", body, ctype);
}

/// 图标缓存文件没有扩展名（PNG / WebP / JPEG 都可能有），按魔数决定 Content-Type。
/// 现代 APK 大量用 WebP 替代 PNG，写死 image/png 会让一部分浏览器/WebView 显示空白。
fn img_ctype(b: &[u8]) -> &'static str {
    if b.len() > 8 && &b[0..4] == b"\x89PNG" {
        "image/png"
    } else if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        "image/webp"
    } else if b.len() > 3 && b[0] == 0xFF && b[1] == 0xD8 {
        "image/jpeg"
    } else if b.len() > 6 && &b[0..3] == b"GIF" {
        "image/gif"
    } else {
        "application/octet-stream"
    }
}

fn http_serve_abs(s: &mut HttpConnection, path: &str, ctype: &str) {
    match fs::read(path) {
        Ok(b) if !b.is_empty() && b.len() <= 4 * 1024 * 1024 => {
            let ct = if ctype == "image/auto" {
                img_ctype(&b)
            } else {
                ctype
            };
            let hdr = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\n\
                 {}Cache-Control: max-age=3600\r\nConnection: close\r\n\r\n",
                ct,
                b.len(), s.cors
            );
            let _ = s.write_all(hdr.as_bytes());
            let _ = s.write_all(&b);
        }
        _ => http_reply(s, "err=notfound\n", "text/plain; charset=utf-8"),
    }
}

fn http_serve_file(s: &mut HttpConnection, name: &str) {
    if name.contains("..") || name.contains('\\') {
        http_reply(s, "err=bad_path\n", "text/plain; charset=utf-8");
        return;
    }
    let path = format!("{}/{}", st().p.web, name);
    let b = match fs::read(&path) {
        Ok(b) => b,
        Err(_) => {
            http_reply(s, "err=no_webroot\n", "text/plain; charset=utf-8");
            return;
        }
    };
    let ctype = if name.contains(".html") {
        "text/html; charset=utf-8"
    } else if name.contains(".css") {
        "text/css; charset=utf-8"
    } else if name.contains(".js") {
        "application/javascript; charset=utf-8"
    } else if name.contains(".svg") {
        "image/svg+xml"
    } else {
        "application/octet-stream"
    };
    let hdr = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\n\
         {}Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        ctype,
        b.len(), s.cors
    );
    let _ = s.write_all(hdr.as_bytes());
    let _ = s.write_all(&b);
}

fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit()
        {
            let h = std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("00");
            out.push(u8::from_str_radix(h, 16).unwrap_or(0));
            i += 3;
        } else if b[i] == b'+' {
            out.push(b' ');
            i += 1;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

fn query_get(query: &str, key: &str) -> Option<String> {
    for kv in query.split('&') {
        if let Some(eq) = kv.find('=') {
            if &kv[..eq] == key {
                return Some(url_decode(&kv[eq + 1..]));
            }
        }
    }
    None
}

pub fn http_handle(stream: std::net::TcpStream) {
    let mut s = HttpConnection { stream, cors: String::new(), write_deadline: None };
    if s.stream.set_write_timeout(Some(IO_TIMEOUT)).is_err() { return; }
    let deadline = Instant::now() + IO_TIMEOUT;
    let mut request = Vec::new();
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() { http_status(&mut s, "408 Request Timeout", "err=request_timeout\n", "text/plain"); return; }
        if s.stream.set_read_timeout(Some(remaining)).is_err() { return; }
        let mut chunk = [0u8; 1024];
        match s.stream.read(&mut chunk) {
            Ok(0) => return,
            Ok(n) => request.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => { http_status(&mut s, "408 Request Timeout", "err=request_timeout\n", "text/plain"); return; }
        }
        if request.len() > MAX_HTTP_HEADER { http_status(&mut s, "431 Request Header Fields Too Large", "err=header_too_large\n", "text/plain"); return; }
        if request.windows(4).any(|w| w == b"\r\n\r\n") { break; }
    }
    let text = match std::str::from_utf8(&request) {
        Ok(text) => text,
        Err(_) => { http_status(&mut s, "400 Bad Request", "err=bad_request\n", "text/plain"); return; }
    };
    let (header, body) = text.split_once("\r\n\r\n").unwrap_or(("", ""));
    let mut lines = header.split("\r\n");
    let parts: Vec<&str> = lines.next().unwrap_or("").split_whitespace().collect();
    if parts.len() != 3 || parts[2] != "HTTP/1.1" || !parts[1].starts_with('/') || !body.is_empty() {
        http_status(&mut s, "400 Bad Request", "err=bad_request\n", "text/plain"); return;
    }
    let (method, rawpath) = (parts[0], parts[1]);
    let mut host = None;
    let mut origin = None;
    let mut token = None;
    let mut requested_method = None;
    let mut requested_headers = None;
    for line in lines {
        let (name, value) = match line.split_once(':') {
            Some((n, v)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && !v.bytes().any(|b| (b < 32 && b != b'\t') || b == 127) => (n, v.trim()),
            _ => { http_status(&mut s, "400 Bad Request", "err=bad_header\n", "text/plain"); return; }
        };
        let slot = match name.to_ascii_lowercase().as_str() {
            "host" => Some(&mut host), "origin" => Some(&mut origin), "x-feather-token" => Some(&mut token),
            "access-control-request-method" => Some(&mut requested_method),
            "access-control-request-headers" => Some(&mut requested_headers),
            "content-length" if value != "0" => { http_status(&mut s, "400 Bad Request", "err=body_not_supported\n", "text/plain"); return; }
            "transfer-encoding" => { http_status(&mut s, "400 Bad Request", "err=body_not_supported\n", "text/plain"); return; }
            _ => None,
        };
        if let Some(slot) = slot { if slot.replace(value).is_some() {
            http_status(&mut s, "400 Bad Request", "err=duplicate_header\n", "text/plain"); return;
        }}
    }
    if !host.map(loopback_host).unwrap_or(false) {
        http_status(&mut s, "403 Forbidden", "err=bad_host\n", "text/plain"); return;
    }
    if let Some(origin) = origin {
        if !allowed_origin(origin) { http_status(&mut s, "403 Forbidden", "err=bad_origin\n", "text/plain"); return; }
        s.cors = format!("Access-Control-Allow-Origin: {}\r\nVary: Origin\r\n", origin);
    }
    if method == "OPTIONS" {
        if !matches!(requested_method, Some("GET") | Some("POST"))
            || requested_headers.map(|h| h.split(',').any(|x| !matches!(x.trim().to_ascii_lowercase().as_str(), "x-feather-token" | "content-type"))).unwrap_or(false)
        { http_status(&mut s, "403 Forbidden", "err=bad_preflight\n", "text/plain"); return; }
        s.cors.push_str("Access-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: X-Feather-Token, Content-Type\r\nAccess-Control-Allow-Private-Network: true\r\n");
        http_status(&mut s, "204 No Content", "", "text/plain"); return;
    }
    if method != "GET" && method != "POST" {
        http_status(&mut s, "405 Method Not Allowed", "err=method_not_allowed\n", "text/plain"); return;
    }
    let (path, query) = match rawpath.find('?') {
        Some(i) => (rawpath[..i].to_string(), rawpath[i + 1..].to_string()),
        None => (rawpath.to_string(), String::new()),
    };
    // Cache-producing endpoints and future routes fail closed by default.
    let readonly = matches!(path.as_str(), "/" | "/index.html" | "/style.css" | "/app.js"
        | "/favicon.ico" | "/status" | "/version" | "/games" | "/rules" | "/log");
    if !readonly && !token.map(token_matches).unwrap_or(false) {
        http_status(&mut s, "403 Forbidden", "err=unauthorized\n", "text/plain; charset=utf-8"); return;
    }

    match path.as_str() {
        "/" | "/index.html" => return http_serve_file(&mut s, "index.html"),
        "/style.css" => return http_serve_file(&mut s, "style.css"),
        "/app.js" => return http_serve_file(&mut s, "app.js"),
        "/favicon.ico" => return http_reply(&mut s, "", "image/x-icon"),
        _ => {}
    }

    let cmd: String;
    match path.as_str() {
        "/status" => cmd = "status".into(),
        "/doctor" => cmd = "doctor".into(),
        "/apply" => cmd = "apply".into(),
        "/version" => cmd = "version".into(),
        "/log" => {
            let n = query_get(&query, "n").unwrap_or_else(|| "60".into());
            cmd = format!("log {}", n);
        }
        "/games" => cmd = "pkg list".into(),
        "/games/add" | "/games/del" => {
            cmd = match query_get(&query, "p") {
                Some(p) => format!(
                    "pkg {} {}",
                    if path.ends_with("add") { "add" } else { "del" },
                    p
                ),
                None => "err=missing_pkg".into(),
            }
        }
        "/charge" => {
            cmd = if query.contains("probe") {
                "charge probe".into()
            } else {
                "charge".into()
            }
        }
        "/labels" => cmd = "labels".into(),
        "/icon" => {
            return match query_get(&query, "p") {
                Some(pk) => {
                    let force = query_get(&query, "r")
                        .map(|v| v == "1" || v == "force")
                        .unwrap_or(false);
                    match icon_get(&pk, force) {
                        Some(ip) => http_serve_abs(&mut s, &ip, "image/auto"),
                        None => http_reply(&mut s, "err=no_icon\n", "text/plain; charset=utf-8"),
                    }
                }
                None => http_reply(&mut s, "err=missing_pkg\n", "text/plain; charset=utf-8"),
            };
        }
        "/apps" => cmd = "apps".into(),
        "/app" => {
            let pk = query_get(&query, "p").unwrap_or_default();
            let op = query_get(&query, "op").unwrap_or_default();
            if pk.is_empty() {
                cmd = "err=missing_pkg".into();
            } else if op == "del" {
                cmd = format!("app del {}", pk);
            } else {
                let m = query_get(&query, "m").unwrap_or_else(|| "custom".into());
                let va = query_get(&query, "a")
                    .map(|v| atoi_safe(&v, 100))
                    .unwrap_or(100);
                let vb = query_get(&query, "b")
                    .map(|v| atoi_safe(&v, 100))
                    .unwrap_or(100);
                let vc = query_get(&query, "c").map(|v| atoi_safe(&v, 0)).unwrap_or(0);
                let vd = query_get(&query, "d").map(|v| atoi_safe(&v, 1)).unwrap_or(1);
                cmd = format!("app set {} {} {} {} {} {}", pk, m, va, vb, vc, vd);
            }
        }
        "/rules" => {
            let text = fs::read_to_string(&st().p.rules).unwrap_or_default();
            return http_reply(&mut s, &text, "text/plain; charset=utf-8");
        }
        "/set" => {
            let k = query_get(&query, "k").unwrap_or_default();
            let v = query_get(&query, "v").unwrap_or_default();
            cmd = if k.is_empty() || v.is_empty() {
                "err=bad_query".into()
            } else {
                format!("set {} {}", k, v)
            };
        }
        "/mode" => {
            cmd = match query_get(&query, "m") {
                Some(m) => format!("mode {}", m),
                None => "err=missing_mode".into(),
            };
        }
        "/restore" => cmd = "restore".into(),
        _ => {
            http_reply(&mut s, "err=not_found\n", "text/plain; charset=utf-8");
            return;
        }
    }

    if cmd.starts_with("err=") {
        http_reply(&mut s, &cmd, "text/plain; charset=utf-8");
        return;
    }
    let out = run_cmd(&cmd);
    http_reply(&mut s, &out, "text/plain; charset=utf-8");
}
