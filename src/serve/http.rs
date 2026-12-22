use super::JSON_VERSION;
use super::app::App;
use serde_json::{Value, json};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::Arc;
use std::time::Duration;

const HEAD_LIMIT: usize = 16 * 1024;
const BODY_LIMIT: u64 = 64 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Request<'a> {
    pub(super) method: &'a str,
    pub(super) path: &'a str,
    pub(super) query: Option<&'a str>,
    pub(super) host: Option<&'a str>,
    pub(super) origin: Option<&'a str>,
    pub(super) site: Option<&'a str>,
    pub(super) body: &'a [u8],
}

#[derive(Debug, PartialEq, Eq)]
struct Head<'a> {
    method: &'a str,
    path: &'a str,
    query: Option<&'a str>,
    host: Option<&'a str>,
    origin: Option<&'a str>,
    site: Option<&'a str>,
    length: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Status {
    Ok,
    BadRequest,
    Forbidden,
    NotFound,
    MethodNotAllowed,
    Conflict,
    TooLarge,
    BadGateway,
}

impl Status {
    pub(super) fn code(self) -> u16 {
        match self {
            Status::Ok => 200,
            Status::BadRequest => 400,
            Status::Forbidden => 403,
            Status::NotFound => 404,
            Status::MethodNotAllowed => 405,
            Status::Conflict => 409,
            Status::TooLarge => 413,
            Status::BadGateway => 502,
        }
    }

    pub(super) fn reason(self) -> &'static str {
        match self {
            Status::Ok => "OK",
            Status::BadRequest => "Bad Request",
            Status::Forbidden => "Forbidden",
            Status::NotFound => "Not Found",
            Status::MethodNotAllowed => "Method Not Allowed",
            Status::Conflict => "Conflict",
            Status::TooLarge => "Content Too Large",
            Status::BadGateway => "Bad Gateway",
        }
    }
}

#[derive(Debug)]
pub(super) struct Response {
    pub(super) status: Status,
    pub(super) content_type: &'static str,
    pub(super) body: Vec<u8>,
    pub(super) allow: Option<&'static str>,
}

pub(super) fn json_response(status: Status, v: &Value) -> Response {
    Response {
        status,
        content_type: "application/json",
        body: serde_json::to_vec(v).expect("a JSON value serialises"),
        allow: None,
    }
}

pub(super) fn ok(v: &Value) -> Response {
    json_response(Status::Ok, v)
}

pub(super) fn error(status: Status, message: &str) -> Response {
    json_response(
        status,
        &json!({ "version": JSON_VERSION, "error": message }),
    )
}

pub(super) fn method_not_allowed(allow: &'static str) -> Response {
    Response {
        allow: Some(allow),
        ..error(Status::MethodNotAllowed, "method not allowed")
    }
}

/// A listener on 127.0.0.1; port 0 takes a free one.
pub fn bind(port: u16) -> io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, port))
}

/// Answers every connection on its own thread, until the process ends.
pub fn serve(listener: TcpListener, app: Arc<App>) -> io::Result<()> {
    for stream in listener.incoming() {
        let Ok(stream) = stream else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        let app = Arc::clone(&app);
        std::thread::spawn(move || {
            let _ = answer(stream, &app);
        });
    }
    Ok(())
}

fn answer(stream: TcpStream, app: &App) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let before = head.len();
        reader
            .by_ref()
            .take((HEAD_LIMIT - head.len()) as u64)
            .read_until(b'\n', &mut head)?;
        if head.len() == before || head.len() >= HEAD_LIMIT {
            return write(
                &stream,
                &error(Status::BadRequest, "a request head gltree cannot read"),
                false,
            );
        }
    }
    let head = String::from_utf8_lossy(&head);
    let Ok(h) = parse_head(&head) else {
        return write(
            &stream,
            &error(Status::BadRequest, "a request head gltree cannot read"),
            false,
        );
    };
    if h.length > BODY_LIMIT {
        return write(
            &stream,
            &error(Status::TooLarge, "a request body gltree does not take"),
            false,
        );
    }
    let mut body = Vec::new();
    reader.by_ref().take(h.length).read_to_end(&mut body)?;
    let res = app.handle(&Request {
        method: h.method,
        path: h.path,
        query: h.query,
        host: h.host,
        origin: h.origin,
        site: h.site,
        body: &body,
    });
    write(&stream, &res, h.method == "HEAD")
}

fn parse_head(head: &str) -> Result<Head<'_>, ()> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (method, target) = (
        first.next().unwrap_or_default(),
        first.next().unwrap_or_default(),
    );
    let target = target.split('#').next().unwrap_or_default();
    let (path, query) = match target.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (target, None),
    };
    let mut h = Head {
        method,
        path,
        query,
        host: None,
        origin: None,
        site: None,
        length: 0,
    };
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "host" if h.host.is_some() => return Err(()),
            "host" => h.host = Some(value),
            "origin" => h.origin = Some(value),
            "sec-fetch-site" => h.site = Some(value),
            "content-length" => h.length = value.parse().unwrap_or(u64::MAX),
            _ => {}
        }
    }
    Ok(h)
}

fn write(mut stream: &TcpStream, res: &Response, head_only: bool) -> io::Result<()> {
    let allow = res
        .allow
        .map_or(String::new(), |a| format!("Allow: {a}\r\n"));
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n{allow}Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\nConnection: close\r\n\r\n",
        res.status.code(),
        res.status.reason(),
        res.content_type,
        res.body.len()
    );
    stream.write_all(head.as_bytes())?;
    if !head_only {
        stream.write_all(&res.body)?;
    }
    stream.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_is_read_into_its_fields_and_a_second_host_is_refused() {
        let h = parse_head(
            "POST /api/refresh?x=1 HTTP/1.1\r\nHost: 127.0.0.1:7420\r\norigin: http://127.0.0.1:7420\r\nSec-Fetch-Site: same-origin\r\nContent-Length: 3\r\n\r\n",
        )
        .unwrap();
        assert_eq!(
            (
                h.method, h.path, h.query, h.host, h.origin, h.site, h.length
            ),
            (
                "POST",
                "/api/refresh",
                Some("x=1"),
                Some("127.0.0.1:7420"),
                Some("http://127.0.0.1:7420"),
                Some("same-origin"),
                3
            )
        );
        assert!(
            parse_head("GET / HTTP/1.1\r\nHost: evil.example\r\nHost: 127.0.0.1:7420\r\n\r\n")
                .is_err()
        );
        let h = parse_head("GET /api/families?repo=app#web HTTP/1.1\r\n\r\n").unwrap();
        assert_eq!((h.path, h.query), ("/api/families", Some("repo=app")));
        let h = parse_head("GET /api/families#x?repo=app HTTP/1.1\r\n\r\n").unwrap();
        assert_eq!((h.path, h.query), ("/api/families", None));
    }
}
