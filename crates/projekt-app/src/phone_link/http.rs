//! The little HTTP/1.1 the phone link needs: one request per connection, a bounded head, a body
//! read by the caller as it comes.
//!
//! `tiny_http` is not used here: it allocates in one block whatever is left of an abandoned
//! body, so a lying `Content-Length` aborts the whole process before any token is checked, and
//! it has no read timeout, so a phone that leaves the network blocks a thread forever.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpStream};
use std::time::{Duration, Instant};

/// Largest request line and headers accepted.
const HEAD_LIMIT: usize = 16 * 1024;
/// Time given to a client to send its whole head.
const HEAD_TIME: Duration = Duration::from_secs(10);
const WRITE_TIME: Duration = Duration::from_secs(10);
/// How long what a refused client still sends is thrown away, so that it can read the answer.
const LINGER: Duration = Duration::from_secs(2);

/// Request line and headers, with the first bytes of the body received along with them.
#[derive(Debug)]
pub struct Head {
    pub method: String,
    /// Path without its query.
    pub path: String,
    headers: Vec<(String, String)>,
    pub body_start: Vec<u8>,
}

/// Size announced for the body.
#[derive(Debug, PartialEq, Eq)]
pub enum BodySize {
    Known(u64),
    /// Missing, or sent in chunks: the size would not be known in advance.
    Unknown,
    Invalid,
}

impl Head {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    pub fn body_size(&self) -> BodySize {
        if self.header("Transfer-Encoding").is_some() {
            return BodySize::Unknown;
        }
        let mut sizes = self.headers.iter().filter(|(n, _)| n.eq_ignore_ascii_case("Content-Length"));
        match (sizes.next(), sizes.next()) {
            (None, _) => BodySize::Unknown,
            (Some((_, v)), None) if !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()) => {
                // Too many digits for 64 bits: larger than any limit.
                BodySize::Known(v.parse().unwrap_or(u64::MAX))
            }
            _ => BodySize::Invalid,
        }
    }

    fn parse(head: &[u8], body_start: Vec<u8>) -> Option<Self> {
        let text = std::str::from_utf8(head).ok()?;
        let mut lines = text.split("\r\n");
        let mut words = lines.next()?.split(' ');
        let (method, target, version) = (words.next()?, words.next()?, words.next()?);
        if words.next().is_some() || !version.starts_with("HTTP/1.") || !target.starts_with('/') {
            return None;
        }
        let headers = lines
            .map(|line| {
                let (name, value) = line.split_once(':')?;
                (!name.is_empty() && !name.contains([' ', '\t'])).then(|| (name.to_string(), value.trim().to_string()))
            })
            .collect::<Option<_>>()?;
        let path = target.split('?').next()?.to_string();
        Some(Self { method: method.to_string(), path, headers, body_start })
    }
}

/// Reads a head. `Ok(None)`: something was received, but it is not an acceptable request.
pub fn read_head(stream: &mut TcpStream) -> io::Result<Option<Head>> {
    let deadline = Instant::now() + HEAD_TIME;
    let mut received = Vec::new();
    let mut buffer = [0; 2048];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        stream.set_read_timeout(Some(left))?;
        let n = match stream.read(&mut buffer) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        // The end may straddle two reads.
        let from = received.len().saturating_sub(3);
        received.extend_from_slice(&buffer[..n]);
        if let Some(end) = received[from..].windows(4).position(|w| w == b"\r\n\r\n") {
            let body = received.split_off(from + end + 4);
            received.truncate(from + end);
            return Ok(Head::parse(&received, body));
        }
        if received.len() > HEAD_LIMIT {
            return Ok(None);
        }
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        410 => "Gone",
        411 => "Length Required",
        413 => "Content Too Large",
        507 => "Insufficient Storage",
        _ => "Internal Server Error",
    }
}

/// Answers and ends the connection. Nothing the page needs comes from elsewhere, and neither the
/// page nor its address may be kept or passed on by the browser.
pub fn respond(mut stream: &TcpStream, status: u16, content_type: &str, body: &str) -> io::Result<()> {
    stream.set_write_timeout(Some(WRITE_TIME))?;
    let head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: {content_type}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; \
         base-uri 'none'; form-action 'none'\r\n\r\n",
        reason(status),
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())?;
    stream.flush()?;
    stream.shutdown(Shutdown::Write)?;
    // Closing with unread data resets the connection, and the client may lose the answer.
    let deadline = Instant::now() + LINGER;
    let mut buffer = [0; 16 * 1024];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(());
        }
        stream.set_read_timeout(Some(left))?;
        if stream.read(&mut buffer)? == 0 {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Option<Head> {
        Head::parse(text.as_bytes(), vec![])
    }

    #[test]
    fn a_head_is_parsed() {
        let head = parse("POST /abc?x=1 HTTP/1.1\r\nHost: a\r\ncontent-length: 12").unwrap();
        assert_eq!((head.method.as_str(), head.path.as_str()), ("POST", "/abc"));
        assert_eq!(head.header("HOST"), Some("a"));
        assert_eq!(head.body_size(), BodySize::Known(12));
    }

    #[test]
    fn unreadable_heads_are_refused() {
        for text in ["", "GET", "GET / HTTP/2", "GET http://a/ HTTP/1.1", "GET / x HTTP/1.1", "GET / HTTP/1.1\r\nbroken", "GET / HTTP/1.1\r\na b: c"] {
            assert!(parse(text).is_none(), "{text}");
        }
    }

    #[test]
    fn the_size_of_the_body_must_be_clear() {
        let size = |headers: &str| parse(&format!("POST / HTTP/1.1\r\nHost: a{headers}")).unwrap().body_size();
        assert_eq!(size(""), BodySize::Unknown);
        assert_eq!(size("\r\nContent-Length: 5\r\nTransfer-Encoding: chunked"), BodySize::Unknown);
        assert_eq!(size("\r\nContent-Length: 5\r\nContent-Length: 6"), BodySize::Invalid);
        assert_eq!(size("\r\nContent-Length: -5"), BodySize::Invalid);
        assert_eq!(size("\r\nContent-Length: 99999999999999999999999"), BodySize::Known(u64::MAX));
    }
}
