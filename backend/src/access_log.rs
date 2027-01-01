//! Opt-in access log, enabled only by GRUN_ACCESS_LOG=1.
//!
//! One line per request, to stderr or to the file named by GRUN_ACCESS_LOG_FILE
//! (created with mode 600): time, method, path without the query string, room,
//! HTTP status and duration in ms. For room reports other than Operations only
//! time, method, path and status are written. Headers (and so tokens), query
//! strings, request and response bodies, report contents and client addresses
//! are never read into the log. The response is passed through unchanged.

use axum::{
    Router,
    extract::{Request, State},
    middleware::{self, Next},
    response::Response,
};
use chrono::SecondsFormat;
use std::{
    env,
    ffi::OsStr,
    fs::{File, OpenOptions},
    io::{self, Write},
    path::Path,
    sync::{Arc, Mutex},
    time::Instant,
};

const ENABLE: &str = "GRUN_ACCESS_LOG";
const FILE: &str = "GRUN_ACCESS_LOG_FILE";
const LOGGED_ROOM: &str = "operations-performance";
const MAX_METHOD: usize = 16;
const MAX_PATH: usize = 200;

#[derive(Clone)]
pub struct Sink(Arc<Mutex<Box<dyn Write + Send>>>);

impl Sink {
    pub fn new(writer: impl Write + Send + 'static) -> Self {
        Self(Arc::new(Mutex::new(Box::new(writer))))
    }

    /// `None` unless GRUN_ACCESS_LOG is exactly "1".
    pub fn from_env() -> io::Result<Option<Self>> {
        from_settings(env::var(ENABLE).ok().as_deref(), env::var_os(FILE).as_deref())
    }

    fn write(&self, line: &str) {
        let mut writer = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // A failed log write must never change the response.
        let _ = writeln!(writer, "{line}").and_then(|()| writer.flush());
    }
}

fn from_settings(enable: Option<&str>, file: Option<&OsStr>) -> io::Result<Option<Sink>> {
    if enable != Some("1") {
        return Ok(None);
    }
    match file.filter(|path| !path.is_empty()) {
        None => Ok(Some(Sink::new(io::stderr()))),
        Some(path) => open_private(Path::new(path)).map(|file| Some(Sink::new(file))),
    }
}

fn open_private(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let file = options.mode(0o600).open(path)?;
        // An existing file keeps its old mode on open; narrow it as well.
        file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        Ok(file)
    }
    #[cfg(not(unix))]
    options.open(path)
}

/// Adds the logging layer only when a sink is given; otherwise the router is returned as is.
pub fn wrap(router: Router, sink: Option<Sink>) -> Router {
    match sink {
        Some(sink) => router.layer(middleware::from_fn_with_state(sink, log)),
        None => router,
    }
}

async fn log(State(sink): State<Sink>, request: Request, next: Next) -> Response {
    let started = Instant::now();
    let method = request.method().as_str().to_owned();
    let path = request.uri().path().to_owned();
    let response = next.run(request).await;
    let time = crate::clock::now().to_rfc3339_opts(SecondsFormat::Millis, true);
    sink.write(&line(&time, &method, &path, response.status().as_u16(), started.elapsed().as_millis()));
    response
}

fn line(time: &str, method: &str, path: &str, status: u16, ms: u128) -> String {
    let (method, shown) = (clean(method, MAX_METHOD), clean(path, MAX_PATH));
    match room(path) {
        Some(LOGGED_ROOM) => format!(
            "access time={time} method={method} path={shown} room={LOGGED_ROOM} status={status} ms={ms}"
        ),
        Some(_) => format!("access time={time} method={method} path={shown} status={status}"),
        None => format!("access time={time} method={method} path={shown} status={status} ms={ms}"),
    }
}

/// The room of a `/api/hermes/rooms/{room}/report` path, as written in the URL.
fn room(path: &str) -> Option<&str> {
    path.strip_prefix("/api/hermes/rooms/")?
        .strip_suffix("/report")
        .filter(|room| !room.is_empty() && !room.contains('/'))
}

/// Keeps one log line one line: only URL-safe characters, cut to `max` characters.
fn clean(text: &str, max: usize) -> String {
    text.chars()
        .take(max)
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-._~/%!$&'()*+,;=:@".contains(c) {
                c
            } else {
                '?'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{extract::Path as UrlPath, http::StatusCode, routing::get};

    const BAIT: &str = "BAIT-umpan-token-3f9c2a7e5d1b4c8a9e6f0d2b7a4c1e8f";

    #[derive(Clone, Default)]
    struct Buffer(Arc<Mutex<Vec<u8>>>);

    impl Write for Buffer {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Buffer {
        fn text(&self) -> String {
            String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
        }
    }

    // Stand-in for the real routes: the status depends only on the room.
    fn routes() -> Router {
        let report = get(|UrlPath(room): UrlPath<String>| async move {
            match room.as_str() {
                LOGGED_ROOM => (StatusCode::OK, "operations report body"),
                "sales-marketing" => (StatusCode::UNAUTHORIZED, "sales body"),
                _ => (StatusCode::NOT_FOUND, "no room"),
            }
        });
        let api = Router::new()
            .route("/hermes/rooms/{room}/report", report)
            .route("/unavailable", get(|| async { (StatusCode::SERVICE_UNAVAILABLE, "down") }))
            .fallback(|| async { (StatusCode::NOT_FOUND, "missing") });
        Router::new().nest("/api", api)
    }

    async fn serve(router: Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        base
    }

    /// Replaces the time and the ms value so lines can be compared exactly.
    fn normalize(line: &str) -> String {
        line.split(' ')
            .map(|field| match field.split_once('=') {
                Some(("time", value)) => {
                    assert!(chrono::DateTime::parse_from_rfc3339(value).is_ok(), "{value}");
                    "time=T".to_owned()
                }
                Some(("ms", value)) => {
                    assert!(value.parse::<u128>().is_ok(), "{value}");
                    "ms=N".to_owned()
                }
                _ => field.to_owned(),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[tokio::test]
    async fn one_line_per_request_for_each_status() {
        let buffer = Buffer::default();
        let base = serve(wrap(routes(), Some(Sink::new(buffer.clone())))).await;
        let client = reqwest::Client::new();
        let bearer = format!("Bearer {BAIT}");
        let query = format!("/api/nope?token={BAIT}&q=1");
        let calls = [
            (reqwest::Method::GET, "/api/hermes/rooms/operations-performance/report", 200),
            (reqwest::Method::GET, "/api/hermes/rooms/sales-marketing/report", 401),
            (reqwest::Method::GET, "/api/hermes/rooms/unknown/report", 404),
            (reqwest::Method::GET, query.as_str(), 404),
            (reqwest::Method::POST, "/api/hermes/rooms/operations-performance/report", 405),
            (reqwest::Method::GET, "/api/unavailable", 503),
        ];
        for (method, path, status) in calls {
            let response = client
                .request(method, format!("{base}{path}"))
                .header("authorization", &bearer)
                .header("x-access-code", BAIT)
                .header("cookie", format!("session={BAIT}"))
                .body(format!("{{\"token\":\"{BAIT}\"}}"))
                .send()
                .await
                .unwrap();
            assert_eq!(response.status().as_u16(), status, "{path}");
        }
        let lines = buffer.text().lines().map(normalize).collect::<Vec<_>>();
        assert_eq!(
            lines,
            [
                "access time=T method=GET path=/api/hermes/rooms/operations-performance/report room=operations-performance status=200 ms=N",
                "access time=T method=GET path=/api/hermes/rooms/sales-marketing/report status=401",
                "access time=T method=GET path=/api/hermes/rooms/unknown/report status=404",
                "access time=T method=GET path=/api/nope status=404 ms=N",
                "access time=T method=POST path=/api/hermes/rooms/operations-performance/report room=operations-performance status=405 ms=N",
                "access time=T method=GET path=/api/unavailable status=503 ms=N",
            ]
        );
        let text = buffer.text();
        for secret in [BAIT, "BAIT", "token", "Bearer", "session", "?", "body", "127.0.0.1"] {
            assert!(!text.contains(secret), "log contains {secret:?}");
        }
    }

    #[tokio::test]
    async fn without_a_sink_responses_are_unchanged_and_nothing_is_logged() {
        let buffer = Buffer::default();
        let plain = serve(wrap(routes(), None)).await;
        let logged = serve(wrap(routes(), Some(Sink::new(buffer.clone())))).await;
        let client = reqwest::Client::new();
        let headers = |r: &reqwest::Response| {
            let mut h = r
                .headers()
                .iter()
                .filter(|(k, _)| *k != "date")
                .map(|(k, v)| (k.to_string(), v.as_bytes().to_vec()))
                .collect::<Vec<_>>();
            h.sort();
            h
        };
        for path in [
            "/api/hermes/rooms/sales-marketing/report",
            "/api/hermes/rooms/operations-performance/report",
            "/api/nope",
        ] {
            let get = |base: &str| {
                client
                    .get(format!("{base}{path}"))
                    .header("authorization", format!("Bearer {BAIT}"))
                    .send()
            };
            let (a, b) = (get(&plain).await.unwrap(), get(&logged).await.unwrap());
            assert_eq!(a.status(), b.status(), "{path}");
            assert_eq!(headers(&a), headers(&b), "{path}");
            assert_eq!(a.bytes().await.unwrap(), b.bytes().await.unwrap(), "{path}");
        }
        // Only the logged server wrote lines: one per request it served.
        assert_eq!(buffer.text().lines().count(), 3);
    }

    #[test]
    fn only_exactly_one_enables_the_log() {
        for value in [None, Some(""), Some("0"), Some("true"), Some("yes"), Some(" 1")] {
            assert!(from_settings(value, None).unwrap().is_none(), "{value:?}");
        }
        assert!(from_settings(Some("1"), None).unwrap().is_some());
        assert!(from_settings(Some("1"), Some(OsStr::new(""))).unwrap().is_some());
    }

    #[cfg(unix)]
    #[test]
    fn log_file_is_private_and_appended() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("access.log");
        std::fs::write(&path, "old\n").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let sink = from_settings(Some("1"), Some(path.as_os_str())).unwrap().unwrap();
        sink.write("new");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old\nnew\n");
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        let fresh = dir.path().join("fresh.log");
        from_settings(Some("1"), Some(fresh.as_os_str())).unwrap().unwrap().write("x");
        assert_eq!(std::fs::metadata(&fresh).unwrap().permissions().mode() & 0o777, 0o600);
    }

    #[test]
    fn unopenable_file_is_an_error() {
        assert!(from_settings(Some("1"), Some(OsStr::new("/nonexistent-dir/access.log"))).is_err());
    }

    #[test]
    fn room_is_read_only_from_the_report_path() {
        assert_eq!(room("/api/hermes/rooms/operations-performance/report"), Some(LOGGED_ROOM));
        assert_eq!(room("/api/hermes/rooms/sales-marketing/report"), Some("sales-marketing"));
        for path in ["/api/hermes/rooms//report", "/api/hermes/rooms/a/b/report", "/api/hermes/rooms/x", "/api/chat", "/"] {
            assert_eq!(room(path), None, "{path}");
        }
    }

    #[test]
    fn path_and_method_stay_on_one_line() {
        assert_eq!(clean("/a b\n\"c\"\u{e9}", 50), "/a?b??c??");
        assert_eq!(clean(&"x".repeat(500), MAX_PATH).len(), MAX_PATH);
        let line = line("T", "GET\nX", "/api/x\r\nforged", 200, 1);
        assert_eq!(line, "access time=T method=GET?X path=/api/x??forged status=200 ms=1");
    }
}
