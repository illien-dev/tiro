//! HTTP as the worker speaks it: the local llama-server over a plain socket, and the
//! internet (the downloads of the models and of an update, GitHub's answer) through WinHTTP
//! on Windows, which the system brings with its TLS, its root certificates and its proxy,
//! and through ureq elsewhere. A status is never an error here: the caller reads it.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

/// How long a server on the internet has to take the connection, and to send each part of
/// its answer.
const CONNECT: Duration = Duration::from_secs(30);
const ANSWER: Duration = Duration::from_secs(60);
const AGENT: &str = concat!("argoz/", env!("CARGO_PKG_VERSION"));

pub struct Request<'a> {
    url: &'a str,
    headers: Vec<(&'a str, String)>,
    /// Of a request to the local server: the whole exchange ends within it.
    limit: Option<Duration>,
}

impl<'a> Request<'a> {
    /// A request to a server on the internet: its redirects are followed (Hugging Face
    /// answers with one to its CDN).
    pub fn remote(url: &'a str) -> Self {
        Self { url, headers: Vec::new(), limit: None }
    }

    /// A request to the local llama-server (`http://127.0.0.1:<port>/…`): no proxy, and the
    /// whole exchange within `limit`.
    pub fn local(url: &'a str, limit: Duration) -> Self {
        Self { url, headers: Vec::new(), limit: Some(limit) }
    }

    pub fn header(mut self, name: &'a str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    pub fn get(self) -> Result<Response, String> {
        self.send(None)
    }

    /// Posts `json`.
    pub fn post(self, json: &str) -> Result<Response, String> {
        self.header("Content-Type", "application/json").send(Some(json))
    }

    fn send(self, body: Option<&str>) -> Result<Response, String> {
        match self.limit {
            Some(limit) => local(&self, body, Instant::now() + limit).map_err(|e| e.to_string()),
            None => remote::send(&self, body),
        }
    }
}

/// An answer: its status, and its body as it comes. Dropping it closes the connection.
pub struct Response {
    pub status: u16,
    body: Box<dyn Read + Send>,
}

impl Read for Response {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.body.read(buf)
    }
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

/// A socket whose every read ends by its instant.
struct Timed(TcpStream, Instant);

impl Timed {
    fn left(&self) -> io::Result<Duration> {
        match self.1.saturating_duration_since(Instant::now()) {
            Duration::ZERO => Err(io::ErrorKind::TimedOut.into()),
            left => Ok(left),
        }
    }
}

impl Read for Timed {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.set_read_timeout(Some(self.left()?))?;
        self.0.read(buf)
    }
}

/// A body sent in chunks, each after a line with its size in hexadecimal; one of size 0 ends it.
struct Chunked<R> {
    from: R,
    /// What is left of the chunk being read; `None` once the last one came.
    left: Option<u64>,
}

impl<R: BufRead> Read for Chunked<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == Some(0) {
            // The line that ends the chunk before, then this one's size.
            let mut line = String::new();
            while line.trim().is_empty() {
                line.clear();
                if self.from.read_line(&mut line)? == 0 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
            }
            let size = line.trim().split(';').next().unwrap_or_default();
            let size = u64::from_str_radix(size, 16).map_err(|_| invalid("not a chunk's size"))?;
            self.left = (size > 0).then_some(size);
        }
        let Some(left) = self.left else {
            return Ok(0);
        };
        let len = buf.len().min(left as usize);
        let read = self.from.read(&mut buf[..len])?;
        if read == 0 && len > 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.left = Some(left - read as u64);
        Ok(read)
    }
}

/// One exchange with the local server on a connection of its own: HTTP/1.1, by hand.
fn local(request: &Request, body: Option<&str>, end: Instant) -> io::Result<Response> {
    let rest = request.url.strip_prefix("http://").ok_or_else(|| invalid("not a local address"))?;
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let address = host.to_socket_addrs()?.next().ok_or_else(|| invalid("no address"))?;
    let timed = Timed(TcpStream::connect_timeout(&address, end.saturating_duration_since(Instant::now()))?, end);
    let verb = if body.is_some() { "POST" } else { "GET" };
    let mut ask = format!("{verb} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n");
    for (name, value) in &request.headers {
        ask += &format!("{name}: {value}\r\n");
    }
    if let Some(body) = body {
        ask += &format!("Content-Length: {}\r\n", body.len());
    }
    ask += "\r\n";
    ask += body.unwrap_or_default();
    timed.0.set_write_timeout(Some(timed.left()?))?;
    (&timed.0).write_all(ask.as_bytes())?;
    let mut reader = BufReader::new(timed);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let status = line.split(' ').nth(1).and_then(|status| status.parse().ok()).ok_or_else(|| invalid("not HTTP"))?;
    let (mut chunked, mut length) = (false, None);
    loop {
        line.clear();
        reader.read_line(&mut line)?;
        let header = line.trim().to_ascii_lowercase();
        if header.is_empty() {
            break;
        }
        if let Some(value) = header.strip_prefix("content-length:") {
            length = value.trim().parse::<u64>().ok();
        }
        chunked |= header.starts_with("transfer-encoding:") && header.contains("chunked");
    }
    let body: Box<dyn Read + Send> = match length {
        _ if chunked => Box::new(Chunked { from: reader, left: Some(0) }),
        Some(length) => Box::new(reader.take(length)),
        // Until the server closes the connection.
        None => Box::new(reader),
    };
    Ok(Response { status, body })
}

#[cfg(windows)]
mod remote {
    use super::*;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};

    type Handle = *mut c_void;

    /// The proxy the system is set to, found as the browsers find it.
    const AUTOMATIC_PROXY: u32 = 4;
    const SECURE: u32 = 0x0080_0000;
    /// `WINHTTP_OPTION_DECOMPRESSION` and its gzip and deflate flags.
    const DECOMPRESSION: u32 = 118;
    const EVERY_ENCODING: u32 = 3;
    /// `WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER`.
    const STATUS_NUMBER: u32 = 19 | 0x2000_0000;

    #[link(name = "winhttp")]
    extern "system" {
        fn WinHttpOpen(agent: *const u16, access: u32, proxy: *const u16, bypass: *const u16, flags: u32) -> Handle;
        fn WinHttpConnect(session: Handle, host: *const u16, port: u16, reserved: u32) -> Handle;
        fn WinHttpOpenRequest(
            connection: Handle,
            verb: *const u16,
            path: *const u16,
            version: *const u16,
            referrer: *const u16,
            accept: *const *const u16,
            flags: u32,
        ) -> Handle;
        fn WinHttpSetTimeouts(handle: Handle, resolve: i32, connect: i32, send: i32, receive: i32) -> i32;
        fn WinHttpSetOption(handle: Handle, option: u32, value: *const c_void, len: u32) -> i32;
        fn WinHttpSendRequest(
            request: Handle,
            headers: *const u16,
            headers_len: u32,
            body: *const c_void,
            body_len: u32,
            total_len: u32,
            context: usize,
        ) -> i32;
        fn WinHttpReceiveResponse(request: Handle, reserved: *mut c_void) -> i32;
        fn WinHttpQueryHeaders(
            request: Handle,
            info: u32,
            name: *const u16,
            buffer: *mut c_void,
            len: *mut u32,
            index: *mut u32,
        ) -> i32;
        fn WinHttpQueryDataAvailable(request: Handle, available: *mut u32) -> i32;
        fn WinHttpReadData(request: Handle, buffer: *mut c_void, len: u32, read: *mut u32) -> i32;
        fn WinHttpCloseHandle(handle: Handle) -> i32;
    }

    /// The request, its connection and its session, closed in that order.
    struct Handles([Handle; 3]);

    // SAFETY: WinHTTP's handles are used from any thread, one at a time.
    unsafe impl Send for Handles {}

    impl Drop for Handles {
        fn drop(&mut self) {
            for handle in self.0 {
                // SAFETY: a handle this owns, closed once; a null one was never opened.
                unsafe { WinHttpCloseHandle(handle) };
            }
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// The failure of the WinHTTP call that just returned `result`, if it is one.
    fn done(result: i32) -> io::Result<()> {
        if result != 0 {
            return Ok(());
        }
        let code = io::Error::last_os_error().raw_os_error().unwrap_or(0);
        Err(match code {
            12002 => io::ErrorKind::TimedOut.into(),
            12007 => io::Error::other("the server's name was not found"),
            12029 => io::Error::other("no connection to the server"),
            12030 => io::Error::other("the connection was cut"),
            12175 => io::Error::other("the secure connection failed"),
            _ => io::Error::other(format!("WinHTTP error {code}")),
        })
    }

    impl Read for Handles {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let (mut ready, mut read) = (0u32, 0u32);
            // SAFETY: the request's handle, out-pointers to locals, and no more bytes asked
            // for than `buf` holds.
            unsafe {
                done(WinHttpQueryDataAvailable(self.0[0], &mut ready))?;
                let len = (ready as usize).min(buf.len()) as u32;
                done(WinHttpReadData(self.0[0], buf.as_mut_ptr().cast(), len, &mut read))?;
            }
            Ok(read as usize)
        }
    }

    pub fn send(request: &Request, body: Option<&str>) -> Result<Response, String> {
        let (secure, rest) = match request.url.split_once("://") {
            Some(("https", rest)) => (true, rest),
            Some(("http", rest)) => (false, rest),
            _ => return Err(format!("not a web address: {}", request.url)),
        };
        let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let (host, port) = match host.rsplit_once(':') {
            Some((host, port)) => (host, port.parse().map_err(|_| format!("not a port: {port}"))?),
            None => (host, if secure { 443 } else { 80 }),
        };
        let headers: String = request.headers.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
        let as_it_is = request.headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("Accept-Encoding"));
        let (verb, body) = (if body.is_some() { "POST" } else { "GET" }, body.unwrap_or_default());
        let mut it = Handles([null_mut(); 3]);
        // SAFETY: every string is NUL-terminated and outlives its call, `body` outlives the
        // send, the out-pointers are to locals, and each handle is `it`'s, closed when it drops.
        let status = unsafe {
            it.0[2] = WinHttpOpen(wide(AGENT).as_ptr(), AUTOMATIC_PROXY, null(), null(), 0);
            it.0[1] = WinHttpConnect(it.0[2], wide(host).as_ptr(), port, 0);
            let path = wide(if path.is_empty() { "/" } else { path });
            let flags = if secure { SECURE } else { 0 };
            let handle = WinHttpOpenRequest(it.0[1], wide(verb).as_ptr(), path.as_ptr(), null(), null(), null(), flags);
            it.0[0] = handle;
            (|| {
                done(i32::from(!handle.is_null()))?;
                let (connect, answer) = (CONNECT.as_millis() as i32, ANSWER.as_millis() as i32);
                done(WinHttpSetTimeouts(handle, 0, connect, connect, answer))?;
                // A body asked for as it is (a file with a size and a hash) stays so.
                if !as_it_is {
                    let every = EVERY_ENCODING;
                    done(WinHttpSetOption(handle, DECOMPRESSION, (&raw const every).cast(), 4))?;
                }
                // No headers are a null pointer; the others, a string that says where it ends.
                let (len, headers) = (body.len() as u32, wide(&headers));
                let (headers, ends) = if headers.len() > 1 { (headers.as_ptr(), u32::MAX) } else { (null(), 0) };
                done(WinHttpSendRequest(handle, headers, ends, body.as_ptr().cast(), len, len, 0))?;
                done(WinHttpReceiveResponse(handle, null_mut()))?;
                let (mut status, mut size) = (0u32, 4u32);
                done(WinHttpQueryHeaders(handle, STATUS_NUMBER, null(), (&raw mut status).cast(), &mut size, null_mut()))?;
                Ok(status as u16)
            })()
            .map_err(|e: io::Error| e.to_string())?
        };
        Ok(Response { status, body: Box::new(it) })
    }
}

#[cfg(not(windows))]
mod remote {
    use super::*;

    pub fn send(request: &Request, body: Option<&str>) -> Result<Response, String> {
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .user_agent(AGENT)
            .timeout_connect(Some(CONNECT))
            .timeout_recv_response(Some(ANSWER))
            .http_status_as_error(false)
            .max_redirects(10)
            .build()
            .into();
        let response = match body {
            Some(body) => {
                let mut ask = agent.post(request.url);
                for (name, value) in &request.headers {
                    ask = ask.header(*name, value);
                }
                ask.send(body)
            }
            None => {
                let mut ask = agent.get(request.url);
                for (name, value) in &request.headers {
                    ask = ask.header(*name, value);
                }
                ask.call()
            }
        }
        .map_err(|e| e.to_string())?;
        Ok(Response { status: response.status().as_u16(), body: Box::new(response.into_body().into_reader()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_in_chunks_is_read_whole_and_ends_at_the_last_one() {
        let sent = "5\r\nhello\r\n3;note=1\r\n, a\r\n1\r\nb\r\n0\r\n\r\nnot the body";
        let mut body = String::new();
        Chunked { from: sent.as_bytes(), left: Some(0) }.read_to_string(&mut body).unwrap();
        assert_eq!(body, "hello, ab");
    }

    #[test]
    fn a_body_cut_before_its_last_chunk_is_an_error() {
        for cut in ["5\r\nhel", "5\r\nhello\r\n"] {
            let mut body = String::new();
            assert!(Chunked { from: cut.as_bytes(), left: Some(0) }.read_to_string(&mut body).is_err(), "{cut:?}");
        }
    }
}
