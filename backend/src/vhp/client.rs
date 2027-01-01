//! Permintaan ke VHP lewat curl, seperti konektor lain di backend ini. Kredensial dan token dikirim lewat stdin,
//! dan isi respons tidak pernah masuk log atau pesan galat.

use super::{Account, Endpoint, Login, expiry, session::{Sessions, lock}};
use crate::snapshots::write_json;
use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read as _, Write as _},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const ATTEMPTS: u32 = 3;
const LOGIN_SECONDS: u32 = 30;
/// Laporan beberapa hari dapat memuat ribuan baris.
const REPORT_SECONDS: u32 = 120;
const MAX_BYTES: u64 = 64 * 1024 * 1024;
/// Batas sendiri per akun dan hari WITA. VHP tidak menulis batas untuk endpoint laporan, dan biayanya belum pasti.
pub(super) const DAILY_LIMIT: u32 = 24;
/// Hari yang jumlah requestnya tetap tercatat, supaya biaya bulanan dapat dicocokkan dengan tagihan.
const COUNTED_DAYS: usize = 100;
/// Log audit diganti setelah sebesar ini. Satu berkas sebelumnya disimpan.
const AUDIT_BYTES: u64 = 1024 * 1024;
/// Jeda dari server yang masih ditunggu. Lebih lama dari ini, penarikan berhenti.
const MAX_WAIT: u64 = 60;

#[derive(Debug, PartialEq)]
enum Failure {
    /// Kode keluar curl.
    Network(i32),
    Tls,
    /// Detik dari `Retry-After`, bila ada.
    Limited(Option<u64>),
    Http(u16),
    /// Sesi tidak diterima lagi.
    Session,
    Invalid(&'static str),
}

impl Failure {
    /// Jeda sebelum percobaan berikutnya. `None` berarti tidak ada gunanya diulang.
    fn wait(&self, attempt: u32, unit: Duration) -> Option<Duration> {
        let backoff = unit * 2_u32.pow(attempt);
        match self {
            Self::Network(_) | Self::Http(500..) => Some(backoff),
            Self::Limited(None) => Some(backoff * 4),
            Self::Limited(Some(seconds)) => (*seconds <= MAX_WAIT).then(|| backoff.max(Duration::from_secs(*seconds))),
            _ => None,
        }
    }

    fn explain(&self) -> String {
        match self {
            Self::Network(28) => "tidak menjawab dalam batas waktu".into(),
            Self::Network(code) => format!("tidak terjangkau (curl {code})"),
            Self::Tls => "ditolak karena sertifikat TLS-nya tidak sah".into(),
            Self::Limited(Some(seconds)) => format!("membatasi permintaan dan meminta jeda {seconds} detik"),
            Self::Limited(None) => "membatasi permintaan".into(),
            Self::Http(code) => format!("mengembalikan HTTP {code}"),
            Self::Session => "menolak sesi".into(),
            Self::Invalid(reason) => format!("mengirim respons yang tidak valid: {reason}"),
        }
    }
}

pub(crate) struct Client {
    pub(super) account: Account,
    login: Login,
    sessions: Sessions,
    pub(super) data: PathBuf,
    /// Batas harian yang berlaku. Tidak pernah melebihi `DAILY_LIMIT`.
    limit: u32,
}

/// Jumlah request per tanggal WITA, termasuk login dan percobaan ulang.
fn book(data: &Path, account: Account) -> BTreeMap<String, u32> {
    let read = || -> Option<_> { serde_json::from_slice(&fs::read(data.join(account.id()).join("pemakaian.json")).ok()?).ok() };
    read().unwrap_or_default()
}

pub(super) fn used(data: &Path, account: Account, date: NaiveDate) -> u32 {
    book(data, account).get(&date.to_string()).copied().unwrap_or_default()
}

pub(super) fn used_since(data: &Path, account: Account, date: NaiveDate) -> u32 {
    book(data, account).range(date.to_string()..).map(|(_, count)| count).sum()
}

/// Satu baris log audit. Isinya siapa, apa, kapan, dan hasilnya: tanpa kredensial, token, atau angka bisnis.
/// Kegagalan mencatat tidak menggagalkan pekerjaannya.
pub(super) fn audit(data: &Path, entry: Value) {
    let path = data.join("audit.jsonl");
    if path.metadata().is_ok_and(|state| state.len() > AUDIT_BYTES) {
        let _ = fs::rename(&path, data.join("audit-sebelumnya.jsonl"));
    }
    let mut options = fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let _ = options.open(path).and_then(|mut file| file.write_all(format!("{entry}\n").as_bytes()));
}

impl Client {
    pub(super) fn new(account: Account, login: Login, private: PathBuf, data: PathBuf) -> Result<Self> {
        let folder = data.join(account.id());
        fs::create_dir_all(&folder).context("Penyimpanan VHP tidak dapat dibuat.")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for path in [&data, &folder] {
                fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
            }
        }
        Ok(Self { account, login, sessions: Sessions::new(private, account), data, limit: DAILY_LIMIT })
    }

    /// Server tiruan hanya dapat dipakai lewat HTTP loopback di mode fixture.
    pub(super) fn synthetic(&self) -> bool {
        self.login.base.scheme() != "https"
    }

    pub(super) fn folder(&self) -> PathBuf {
        self.data.join(self.account.id())
    }

    /// Mencatat satu request sebelum dikirim, supaya request yang terputus tetap terhitung.
    fn spend(&self) -> Result<()> {
        let _lock = lock(&self.folder(), ".pemakaian.lock")?;
        let today = Utc::now().with_timezone(&crate::sales_production::WITA).date_naive();
        let used = used(&self.data, self.account, today);
        ensure!(used < self.limit, "Batas {} request per hari untuk akun VHP {} tercapai. Server tidak dipanggil.", self.limit, self.account.id());
        let mut book = book(&self.data, self.account);
        book.insert(today.to_string(), used + 1);
        while book.len() > COUNTED_DAYS {
            book.pop_first();
        }
        write_json(&self.folder(), "pemakaian.json", &book)
    }

    /// Menghapus kredensial dari teks server sebelum ditampilkan, lalu memendekkannya.
    fn redact(&self, text: &str) -> String {
        let mut text = text.replace(['\r', '\n'], " ");
        for secret in [&self.login.password, &self.login.username] {
            text = text.replace(secret.as_str(), "•••");
        }
        text.chars().take(120).collect()
    }

    fn send(&self, path: &str, body: &Value, seconds: u32) -> Result<Value, Failure> {
        let raw = curl(&format!("{}/{path}", self.login.base), body, seconds)?;
        let value: Value = serde_json::from_slice(&raw).map_err(|_| Failure::Invalid("bukan JSON"))?;
        value.get("response").filter(|response| response.is_object()).cloned().ok_or(Failure::Invalid("tanpa bagian response"))
    }

    fn retry(&self, path: &str, body: &Value, seconds: u32) -> Result<Result<Value, Failure>> {
        let unit = if crate::hermes::fixture_enabled() { Duration::from_millis(5) } else { Duration::from_secs(2) };
        for attempt in 0.. {
            self.spend()?;
            let (at, clock) = (crate::clock::now().with_timezone(&crate::sales_production::WITA), Instant::now());
            let answer = self.send(path, body, seconds);
            let date = |names: [&str; 2]| names.iter().find_map(|name| body["request"][name].as_str());
            audit(&self.data, json!({"waktu": at, "peristiwa": "request", "akun": self.account.id(), "jalur": path, "mulai": date(["fromDate", "fdate"]), "akhir": date(["toDate", "tdate"]),
                "percobaan": attempt + 1, "ms": clock.elapsed().as_millis() as u64, "hasil": answer.as_ref().map_or_else(|failure| failure.explain(), |_| "dijawab".into())}));
            match answer {
                Err(failure) if attempt + 1 < ATTEMPTS => match failure.wait(attempt, unit) {
                    Some(pause) => {
                        eprintln!("VHP {} {path}: server {}. Dicoba lagi.", self.account.id(), failure.explain());
                        std::thread::sleep(pause);
                    }
                    None => return Ok(Err(failure)),
                },
                done => return Ok(done),
            }
        }
        unreachable!("percobaan terakhir selalu kembali")
    }

    fn sign_in(&self) -> Result<(String, Option<DateTime<Utc>>)> {
        let body = json!({"request": {"username": self.login.username, "password": self.login.password}});
        let response = self.retry("authentication", &body, LOGIN_SECONDS)?
            .map_err(|failure| match failure {
                Failure::Session => anyhow::anyhow!("Login VHP {} ditolak (HTTP 401).", self.account.id()),
                failure => anyhow::anyhow!("Login VHP {}: server {}.", self.account.id(), failure.explain()),
            })?;
        let text = |name: &str| response[name].as_str().map(str::trim).unwrap_or_default();
        if text("sessionToken").is_empty() {
            // Password yang salah tidak dicoba ulang, supaya akunnya tidak terkunci.
            bail!("Login VHP {} ditolak: {}", self.account.id(), match text("messageResult") {
                "" => "server tidak mengirim token atau alasan.".into(),
                reason => self.redact(reason),
            });
        }
        let expires_at = expiry(text("sessionExpiredAt"));
        if expires_at.is_none() {
            eprint!("VHP {}: waktu kedaluwarsa sesi tidak terbaca, jadi sesi dipakai sampai server menolaknya. Bentuk responsnya:\n{}", self.account.id(), shape(&response));
        }
        Ok((text("sessionToken").to_owned(), expires_at))
    }

    fn token(&self, rejected: Option<&str>) -> Result<String> {
        self.sessions.token(&self.login, rejected, Utc::now(), || self.sign_in())
    }

    pub(super) fn limited(self, limit: u32) -> Self {
        Self { limit: limit.min(DAILY_LIMIT), ..self }
    }

    pub(super) fn check_in(self, now: DateTime<FixedOffset>) -> Result<Self> {
        self.check(now).map(|_| self)
    }

    /// Login saja, atau memakai sesi yang masih berlaku.
    pub(super) fn check(&self, now: DateTime<FixedOffset>) -> Result<String> {
        self.token(None)?;
        Ok(format!("VHP {}: autentikasi berhasil. Sesi {}.\n", self.account.id(),
            super::session::describe(self.sessions.folder(), self.account, &self.login, now.to_utc())))
    }

    /// Baris satu laporan. Daftar kosong berarti server menjawab tanpa baris, bukan gagal.
    pub(super) fn rows(&self, endpoint: Endpoint, start: NaiveDate, end: NaiveDate) -> Result<Vec<Value>> {
        let mut token = self.token(None)?;
        for renewed in [false, true] {
            let body = endpoint.body(&self.login.username, &token, start, end);
            match self.retry(&endpoint.path(), &body, REPORT_SECONDS)?.and_then(|response| {
                let form = shape(&response);
                list(endpoint, response).inspect_err(|failure| if matches!(failure, Failure::Invalid(_)) {
                    eprint!("Bentuk respons {}:\n{form}", endpoint.id());
                })
            }) {
                Err(Failure::Session) if !renewed => token = self.token(Some(&token))?,
                found => return found.map_err(|failure| anyhow::anyhow!("VHP {} {}: server {}.", self.account.id(), endpoint.id(), failure.explain())),
            }
        }
        unreachable!("putaran kedua selalu kembali")
    }
}

/// Bentuk teks tanpa isinya: huruf menjadi `a` dan angka menjadi `9`.
pub(super) fn pattern(text: &str) -> String {
    text.chars().take(40).map(|c| if c.is_numeric() { '9' } else if c.is_alphabetic() { 'a' } else { c }).collect()
}

/// Nama kolom, tipe, dan pola isi satu respons, sampai ke objek di dalamnya. Token hanya disebut panjangnya.
fn shape(response: &Value) -> String {
    let mut out = String::new();
    for (name, value) in response.as_object().into_iter().flatten() {
        let found = match value {
            Value::String(text) if name.to_lowercase().contains("token") => format!("teks {} karakter", text.chars().count()),
            Value::String(text) => {
                format!("teks {} karakter, pola \"{}\"", text.chars().count(), pattern(text))
            }
            Value::Null => "null".into(),
            Value::Bool(_) => "boolean".into(),
            Value::Number(number) => format!("angka {} digit", number.to_string().len()),
            Value::Array(list) => format!("daftar {} isi", list.len()),
            Value::Object(fields) => format!("objek {} kolom\n  {}", fields.len(), shape(value).trim_end().replace('\n', "\n  ")),
        };
        out += &format!("  {name}: {found}\n");
    }
    out
}

/// Daftar baris dari respons laporan yang sesinya diterima.
fn list(endpoint: Endpoint, mut response: Value) -> Result<Vec<Value>, Failure> {
    let accepted = match &response["sessionOkFlag"] {
        Value::Bool(flag) => *flag,
        Value::String(flag) => flag.trim().eq_ignore_ascii_case("true"),
        _ => return Err(Failure::Invalid("tanpa status sesi")),
    };
    if !accepted {
        return Err(Failure::Session);
    }
    let [outer, inner] = endpoint.list();
    match response[outer].take() {
        Value::Object(mut found) => match found.remove(inner) {
            Some(Value::Array(rows)) if rows.iter().all(Value::is_object) => Ok(rows),
            Some(Value::Array(_)) => Err(Failure::Invalid("barisnya bukan objek")),
            // Server menghilangkan daftarnya bila tidak ada baris.
            None if found.is_empty() => Ok(Vec::new()),
            _ => Err(Failure::Invalid("daftar barisnya tidak ditemukan")),
        },
        _ => Err(Failure::Invalid("daftar barisnya tidak ditemukan")),
    }
}

fn curl(url: &str, body: &Value, seconds: u32) -> Result<Vec<u8>, Failure> {
    let proto = if url.starts_with("https:") { "=https" } else { "=http" };
    let mut child = Command::new("curl")
        .args(["--disable", "--silent", "--include", "--connect-timeout", "10", "--max-time", &seconds.to_string(),
            "--proto", proto, "--tlsv1.2", "--request", "POST", "--config", "-"])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| Failure::Invalid("curl tidak tersedia di komputer ini"))?;
    let quoted = Value::String(body.to_string());
    let sent = write!(child.stdin.take().expect("stdin curl dibuat dengan pipe"),
        "url = \"{url}\"\nheader = \"Content-Type: application/json\"\nheader = \"Expect:\"\ndata-binary = {quoted}\n");
    let mut out = Vec::new();
    let read = child.stdout.take().expect("stdout curl dibuat dengan pipe").take(MAX_BYTES + 1).read_to_end(&mut out);
    if out.len() as u64 > MAX_BYTES {
        let _ = child.kill();
    }
    let ended = child.wait();
    if out.len() as u64 > MAX_BYTES {
        return Err(Failure::Invalid("terlalu besar, persempit tanggalnya"));
    }
    match ended.ok().and_then(|status| status.code()) {
        Some(0) if sent.is_ok() && read.is_ok() => split(out),
        // Sertifikat salah atau penyimpanan CA rusak.
        Some(51 | 58 | 60 | 77 | 83 | 90) => Err(Failure::Tls),
        code => Err(Failure::Network(code.unwrap_or(-1))),
    }
}

/// Memisahkan header dan isi, lalu menilai status HTTP-nya.
fn split(mut out: Vec<u8>) -> Result<Vec<u8>, Failure> {
    loop {
        let end = out.windows(4).position(|part| part == b"\r\n\r\n").ok_or(Failure::Invalid("tanpa header HTTP"))?;
        let body = out.split_off(end + 4);
        let head = String::from_utf8_lossy(&out).into_owned();
        let status: u16 = head.split_whitespace().nth(1).and_then(|code| code.parse().ok()).ok_or(Failure::Invalid("tanpa status HTTP"))?;
        out = body;
        match status {
            100..200 => continue,
            200 => return Ok(out),
            401 => return Err(Failure::Session),
            429 => return Err(Failure::Limited(head.lines().filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("retry-after")).and_then(|(_, value)| value.trim().parse().ok()))),
            _ => return Err(Failure::Http(status)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_status_decides_what_is_retried() {
        let answer = |head: &str| split(format!("{head}\r\n\r\n{{}}").into_bytes());
        assert_eq!(answer("HTTP/1.1 200 OK").unwrap(), b"{}");
        assert_eq!(answer("HTTP/1.1 100 Continue\r\n\r\nHTTP/2 200").unwrap(), b"{}");
        let unit = Duration::from_secs(2);
        for (head, failure, waits) in [
            ("HTTP/1.1 429 Slow\r\nRetry-After: 30", Failure::Limited(Some(30)), Some(30)),
            ("HTTP/1.1 429 Slow\r\nRetry-After: 3600", Failure::Limited(Some(3600)), None),
            ("HTTP/1.1 429 Slow", Failure::Limited(None), Some(8)),
            ("HTTP/1.1 503 Down", Failure::Http(503), Some(2)),
            ("HTTP/1.1 404 No", Failure::Http(404), None),
            ("HTTP/1.1 302 Moved\r\nLocation: http://lain", Failure::Http(302), None),
            ("HTTP/1.1 401 No", Failure::Session, None),
        ] {
            let found = answer(head).unwrap_err();
            assert_eq!((found.wait(0, unit), &found), (waits.map(Duration::from_secs), &failure), "{head}");
        }
        assert_eq!(Failure::Network(28).wait(1, unit), Some(Duration::from_secs(4)));
        assert_eq!(Failure::Tls.wait(0, unit), None);
    }

    #[test]
    fn the_login_shape_hides_every_value() {
        let out = shape(&json!({"sessionToken": "Rahasia-77", "sessionExpiredAt": "31 Des 2026", "messageResult": "Halo Budi", "lain": 778899, "kosong": null}));
        for part in ["sessionToken: teks 10 karakter\n", "pola \"99 aaa 9999\"", "pola \"aaaa aaaa\"", "lain: angka 6 digit", "kosong: null"] {
            assert!(out.contains(part), "{part}\n{out}");
        }
        assert!(!["Rahasia", "Budi", "7788", "Des"].iter().any(|value| out.contains(value)), "{out}");
    }

    #[test]
    fn an_empty_list_differs_from_a_broken_one() {
        let rows = |value: Value| list(Endpoint::Reservations, value);
        let with = |detail: Value| json!({"sessionOkFlag": "true", "resDetail": detail});
        assert_eq!(rows(with(json!({"res-detail": [{}]}))).unwrap().len(), 1);
        for empty in [json!({"res-detail": []}), json!({})] {
            assert_eq!(rows(with(empty)).unwrap().len(), 0);
        }
        for broken in [with(json!(null)), with(json!({"lain": []})), with(json!({"res-detail": "x"})), with(json!({"res-detail": [1]})), json!({"resDetail": {}})] {
            assert!(matches!(rows(broken).unwrap_err(), Failure::Invalid(_)));
        }
        assert_eq!(rows(json!({"sessionOkFlag": "false"})).unwrap_err(), Failure::Session);
    }
}
