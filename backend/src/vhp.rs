//! Konektor baca-saja ke VHP REST API V1.0.1. Dua akun, Uluwatu dan Collective, masing-masing dengan server,
//! kredensial, dan sesi sendiri. Respons memuat data tamu, jadi hanya kolom yang dibutuhkan metrik yang dibaca,
//! dan hanya agregatnya yang disimpan. Agen dan halaman hanya membaca simpanan itu (modul `live`), untuk tanggal dan
//! properti di luar cakupan Supabase. Lihat contracts/vhp-api.md.

use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use reqwest::Url;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    env, fs,
    path::{Path, PathBuf},
};

mod aggregate;
mod client;
mod live;
mod probe;
mod pull;
mod reconcile;
mod schedule;
mod session;

use client::Client;
pub(crate) use live::Direct;
#[cfg(test)]
pub(crate) use live::tests as samples;

/// Data yang ditarik dan catatan pemakaiannya. Kredensial dan sesi ada di direktori `GRUN_VHP_ENV_FILE`.
const DATA_DIR: &str = "GRUN_VHP_DATA_DIR";
const ENV_FILE: &str = "GRUN_VHP_ENV_FILE";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Account {
    Uluwatu,
    Collective,
}

impl Account {
    pub(crate) const ALL: [Self; 2] = [Self::Uluwatu, Self::Collective];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Uluwatu => "uluwatu",
            Self::Collective => "collective",
        }
    }

    fn parse(text: &str) -> Result<Self> {
        Self::ALL.into_iter().find(|account| account.id() == text).context("Akun VHP: uluwatu atau collective.")
    }

    fn variable(self, name: &str) -> String {
        format!("VHP_{}_{name}", self.id().to_uppercase())
    }
}

/// Satu-satunya endpoint yang dapat dipanggil. Semuanya laporan. Voucher, transaksi outlet, dan general ledger
/// sengaja tidak ada di sini sampai cakupan dan izinnya dikonfirmasi pemilik data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Endpoint {
    Reservations,
    Inhouse,
    OutOfOrder,
    Journal,
}

impl Endpoint {
    const ALL: [Self; 4] = [Self::Reservations, Self::Inhouse, Self::OutOfOrder, Self::Journal];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Reservations => "rsvList",
            Self::Inhouse => "inhouseGuestList",
            Self::OutOfOrder => "historyOOO",
            Self::Journal => "foJournal",
        }
    }

    fn parse(text: &str) -> Result<Self> {
        Self::ALL.into_iter().find(|endpoint| endpoint.id() == text)
            .context("Endpoint VHP: rsvList, inhouseGuestList, historyOOO, atau foJournal. Endpoint lain tidak diaktifkan.")
    }

    /// Path dari koleksi resmi masing-masing akun. PDF V1.0.1 menulis path lain untuk OOO (`hk/report/oth/oooList`).
    fn path(self) -> String {
        format!("fo/report/oth/{}", self.id())
    }

    fn list(self) -> [&'static str; 2] {
        match self {
            Self::Reservations => ["resDetail", "res-detail"],
            Self::Inhouse => ["inhouseList", "inhouse-list"],
            // Dokumen menulis `oooList`; kedua server mengirim `outputList`.
            Self::OutOfOrder => ["outputList", "output-list"],
            Self::Journal => ["foJournal", "fo-journal"],
        }
    }

    /// Nama parameter tanggal berbeda antar-endpoint. Formatnya selalu MM/DD/YYYY.
    fn body(self, username: &str, token: &str, start: NaiveDate, end: NaiveDate) -> Value {
        let (start, end) = (start.format("%m/%d/%Y").to_string(), end.format("%m/%d/%Y").to_string());
        let mut request = json!({"username": username, "sessionToken": token});
        let (from, to) = if self == Self::OutOfOrder { ("fdate", "tdate") } else { ("fromDate", "toDate") };
        (request[from], request[to]) = (json!(start), json!(end));
        match self {
            Self::Inhouse => request["sorttype"] = json!(1),
            Self::OutOfOrder => (request["disptype"], request["sorttype"]) = (json!("0"), json!("0")),
            _ => {}
        }
        json!({"request": request})
    }
}

/// Kredensial satu akun. Tidak punya `Debug`, supaya tidak ikut tercetak.
struct Login {
    base: Url,
    username: String,
    password: String,
}

/// Berkas privat berisi `NAMA=nilai`. Nilai berkutip ganda adalah string JSON, seperti yang ditulis scripts/vhp.py,
/// jadi `$`, `#`, dan kutip di dalam password tetap utuh.
fn profile(path: &Path) -> Result<HashMap<String, String>> {
    ensure!(path.is_absolute(), "{ENV_FILE} harus jalur absolut.");
    let state = path.symlink_metadata().context("Berkas konfigurasi VHP tidak ditemukan. Jalankan scripts/vhp.py --isi.")?;
    ensure!(state.is_file(), "Konfigurasi VHP harus berupa berkas biasa.");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        ensure!(state.permissions().mode() & 0o777 == 0o600, "Konfigurasi VHP harus bermode 0600.");
        let folder = path.parent().context("Lokasi konfigurasi VHP tidak valid.")?.metadata()?;
        ensure!(folder.permissions().mode() & 0o077 == 0, "Direktori konfigurasi VHP harus privat.");
    }
    let text = fs::read_to_string(path).map_err(|_| anyhow::anyhow!("Konfigurasi VHP tidak terbaca."))?;
    let mut found = HashMap::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')) {
        let (name, value) = line.split_once('=').context("Konfigurasi VHP memuat baris tanpa tanda sama dengan.")?;
        let value = if value.starts_with('"') {
            // Pesan galat serde dapat mengutip nilainya, jadi tidak diteruskan.
            serde_json::from_str(value).map_err(|_| anyhow::anyhow!("Kutipan pada {} tidak valid. Isi ulang dengan scripts/vhp.py --isi.", name.trim()))?
        } else {
            value.to_owned()
        };
        found.insert(name.trim().to_owned(), value);
    }
    Ok(found)
}

/// Kredensial hanya dikirim ke server VHP lewat HTTPS. Server tiruan di loopback hanya untuk tes.
fn base_url(text: &str) -> Result<Url> {
    let url = Url::parse(text.trim_end_matches('/')).map_err(|_| anyhow::anyhow!("Base URL VHP tidak valid."))?;
    let official = |host: &str| {
        host.strip_suffix(".com").and_then(|host| host.rsplit_once(".vhp-node"))
            .is_some_and(|(server, node)| !server.is_empty() && !node.is_empty() && node.bytes().all(|byte| byte.is_ascii_digit()))
    };
    let allowed = match (url.scheme(), url.host_str()) {
        ("https", Some(host)) => official(host),
        ("http", Some("127.0.0.1")) => crate::hermes::fixture_enabled(),
        _ => false,
    };
    ensure!(
        allowed && url.path().ends_with("/rest/vhp") && url.query().is_none() && url.fragment().is_none()
            && url.username().is_empty() && url.password().is_none(),
        "Base URL VHP harus HTTPS ke server vhp-node resmi dan berakhir dengan /rest/vhp."
    );
    Ok(url)
}

impl Login {
    /// `None` bila akun ini belum diisi lengkap.
    fn load(account: Account, values: &HashMap<String, String>) -> Result<Option<Self>> {
        let value = |name| values.get(&account.variable(name)).filter(|value| !value.is_empty());
        let (Some(base), Some(username), Some(password)) = (value("BASE_URL"), value("USERNAME"), value("PASSWORD")) else {
            return Ok(None);
        };
        Ok(Some(Self { base: base_url(base)?, username: username.clone(), password: password.clone() }))
    }
}

struct Settings {
    file: PathBuf,
    data: PathBuf,
}

impl Settings {
    fn from_env() -> Result<Self> {
        let path = |name| env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from).with_context(|| format!("{name} belum diatur. Pakai scripts/vhp.py."));
        let data = path(DATA_DIR)?;
        ensure!(data.is_absolute(), "{DATA_DIR} harus jalur absolut.");
        Ok(Self { file: path(ENV_FILE)?, data })
    }

    fn client(&self, account: Account) -> Result<Client> {
        let login = Login::load(account, &profile(&self.file)?)?
            .with_context(|| format!("Kredensial VHP {} belum diisi. Jalankan scripts/vhp.py --isi {}.", account.id(), account.id()))?;
        Client::new(account, login, self.file.parent().expect("jalur absolut").to_owned(), self.data.clone())
    }
}

/// `YYYY-MM-DD` satu atau dua tanggal.
fn range(dates: &[String], limit: i64) -> Result<(NaiveDate, NaiveDate)> {
    let day = |text: &String| text.parse::<NaiveDate>().map_err(|_| anyhow::anyhow!("Tanggal memakai format YYYY-MM-DD."));
    let (start, end) = match dates {
        [one] => (day(one)?, day(one)?),
        [start, end] => (day(start)?, day(end)?),
        _ => bail!("Sebut satu tanggal, atau tanggal awal dan akhir."),
    };
    ensure!(start <= end && (end - start).num_days() < limit, "Rentang paling panjang {limit} hari, dan tanggal awal tidak melewati akhir.");
    Ok((start, end))
}

/// Perintah `--vhp-*`. Keluarannya tidak pernah memuat kredensial, token, atau data tamu.
pub(crate) fn command(action: &str, args: &[String], now: DateTime<FixedOffset>) -> Result<String> {
    let settings = Settings::from_env()?;
    match (action, args) {
        ("--vhp-status", []) => status(&settings, now),
        ("--vhp-check", [account]) => settings.client(Account::parse(account)?)?.check(now),
        ("--vhp-probe", [account, endpoint, dates @ ..]) => {
            let (start, end) = range(dates, probe::MAX_DAYS)?;
            probe::run(&settings.client(Account::parse(account)?)?, Endpoint::parse(endpoint)?, start, end, now)
        }
        ("--vhp-pull", [account, endpoint, dates @ ..]) => {
            let (start, end) = range(dates, pull::CHUNK_DAYS)?;
            pull::range(&settings.client(Account::parse(account)?)?, Endpoint::parse(endpoint)?, start, end, now)
        }
        ("--vhp-sync", []) => pull::sync(&settings, schedule::Scope::ALL, now),
        ("--vhp-plan", []) => schedule::run(&settings, true, now),
        ("--vhp-schedule", []) => schedule::run(&settings, false, now),
        ("--vhp-reconcile", [date]) => reconcile::run(&settings.data, date.parse().context("Tanggal memakai format YYYY-MM-DD.")?, now),
        _ => bail!("Perintah VHP: --vhp-status, --vhp-check AKUN, --vhp-probe AKUN ENDPOINT TANGGAL [AKHIR], --vhp-pull AKUN ENDPOINT TANGGAL [AKHIR], --vhp-plan, --vhp-schedule, --vhp-sync, atau --vhp-reconcile TANGGAL."),
    }
}

fn status(settings: &Settings, now: DateTime<FixedOffset>) -> Result<String> {
    let values = profile(&settings.file)?;
    let mut out = schedule::describe(settings.file.parent().expect("jalur absolut"), now.date_naive());
    for account in Account::ALL {
        let state = match Login::load(account, &values) {
            Ok(Some(login)) => {
                let folder = settings.file.parent().expect("jalur absolut");
                format!("kredensial terisi, sesi {}", session::describe(folder, account, &login, now.to_utc()))
            }
            Ok(None) => "kredensial belum lengkap".into(),
            Err(error) => format!("konfigurasi ditolak: {error}"),
        };
        out += &format!("{}: {state}, {} request hari ini\n", account.id(), client::used(&settings.data, account, now.date_naive()));
        out += &pull::describe(&settings.data, account);
    }
    Ok(out)
}

/// Waktu kedaluwarsa dari respons. Dokumen menulis `dd-mm-yyyy hh:mm:ss`, server mengirim `dd-mm-yyyyThh:mm:ssZ`.
/// Belum terbukti apakah `Z` berarti UTC atau waktu Indonesia yang diberi akhiran, jadi dibaca sebagai UTC, batas yang
/// paling akhir. Sesi yang masih berlaku tidak dibuang, dan yang habis lebih awal diketahui dari penolakan server.
fn expiry(text: &str) -> Option<DateTime<Utc>> {
    let text = text.trim().trim_end_matches('Z').replacen('T', " ", 1);
    Some(chrono::NaiveDateTime::parse_from_str(&text, "%d-%m-%Y %H:%M:%S").ok()?.and_utc())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_only_go_to_official_https_hosts() {
        for good in ["https://server.1.vhp-node3.com:8443/VHPMobile4/rest/vhp", "https://a.vhp-node12.com/X/rest/vhp/"] {
            assert!(base_url(good).is_ok(), "{good}");
        }
        for bad in [
            "http://server.1.vhp-node3.com:8443/VHPMobile4/rest/vhp", "https://vhp-node3.com.example.org/rest/vhp",
            "https://server.vhp-node3.com.evil.com/rest/vhp", "https://server.vhp-nodex.com/rest/vhp", "https://example.com/rest/vhp",
            "https://u:p@server.1.vhp-node3.com/rest/vhp", "https://server.1.vhp-node3.com/rest/vhp?x=1", "https://server.1.vhp-node3.com/", "http://127.0.0.1:1/rest/vhp", "",
        ] {
            assert!(base_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn only_report_endpoints_can_be_named() {
        for endpoint in Endpoint::ALL {
            assert_eq!(Endpoint::parse(endpoint.id()).unwrap(), endpoint);
        }
        for refused in ["rsvListVoucher", "outletBillTransaction", "generalLedger", "../authentication", ""] {
            assert!(Endpoint::parse(refused).is_err(), "{refused}");
        }
        let day = "2026-12-05".parse().unwrap();
        let body = |endpoint: Endpoint| endpoint.body("u", "t", day, day)["request"].clone();
        assert_eq!(body(Endpoint::Reservations), json!({"username": "u", "sessionToken": "t", "fromDate": "12/05/2026", "toDate": "12/05/2026"}));
        assert_eq!(body(Endpoint::Inhouse)["sorttype"], json!(1));
        assert_eq!(body(Endpoint::OutOfOrder), json!({"username": "u", "sessionToken": "t", "fdate": "12/05/2026", "tdate": "12/05/2026", "disptype": "0", "sorttype": "0"}));
    }

    #[cfg(unix)]
    #[test]
    fn the_profile_must_be_private_and_keeps_special_characters() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let path = folder.path().join("vhp.env");
        fs::write(&path, "# contoh\nVHP_ULUWATU_BASE_URL=https://a.vhp-node1.com/X/rest/vhp\nVHP_ULUWATU_USERNAME=\"nama\"\nVHP_ULUWATU_PASSWORD=\"a$B#c \\\"d'=\"\nVHP_COLLECTIVE_USERNAME=\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(profile(&path).unwrap_err().to_string().contains("0600"));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let values = profile(&path).unwrap();
        assert_eq!(Login::load(Account::Uluwatu, &values).unwrap().unwrap().password, "a$B#c \"d'=");
        assert!(Login::load(Account::Collective, &values).unwrap().is_none());
        fs::write(&path, "VHP_ULUWATU_PASSWORD=\"rahasia-putus\n").unwrap();
        assert!(!format!("{:#}", profile(&path).unwrap_err()).contains("rahasia"));
    }

    #[test]
    fn the_expiry_is_the_latest_possible_reading() {
        for text in ["31-12-2026 10:00:00", "31-12-2026T10:00:00Z"] {
            assert_eq!(expiry(text).unwrap().to_rfc3339(), "2026-12-31T10:00:00+00:00");
        }
        for bad in ["2026-12-31 10:00:00", "", "31-13-2026 10:00:00"] {
            assert!(expiry(bad).is_none(), "{bad}");
        }
    }
}
