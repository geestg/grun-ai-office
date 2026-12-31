use crate::{company_drive::CompanyDrive, reporting, sales_production};
use anyhow::{Context, Result, ensure};
use axum::{
    Json,
    extract::Path,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use chrono::{DateTime, FixedOffset};
use serde_json::{Value, json};
use std::{env, ffi::OsStr, fs::File, io::Read, path::Path as FsPath};
use subtle::ConstantTimeEq;

const OPERATIONS_FIXTURE_FILE: &str = "GRUN_HERMES_OPERATIONS_FIXTURE_FILE";
const MAX_REPORT_BYTES: u64 = 32 * 1024;

pub async fn report(Path(room): Path<String>, headers: HeaderMap) -> Response {
    match read(&room, &headers).await {
        Ok(value) => Json(value).into_response(),
        Err(status) => (status, Json(json!({"error": status.canonical_reason()}))).into_response(),
    }
}

async fn read(room: &str, headers: &HeaderMap) -> Result<Value, StatusCode> {
    let room = authorize_room(room, headers)?;
    let fixture_on = fixture_enabled();
    if fixture_on || matches!(room, Room::Operations) {
        return room.read_fixture(fixture_on, include_str!("../fixtures/hermes-operations-report.json"));
    }
    tokio::task::spawn_blocking(published_report)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
}

#[derive(Clone, Copy)]
pub(crate) enum Room {
    Sales,
    Operations,
}

pub(crate) struct SalesFixture {
    pub report: Value,
    pub snapshot_at: DateTime<FixedOffset>,
}

impl Room {
    pub(crate) fn parse(id: &str) -> Result<Self, StatusCode> {
        match id {
            "sales-marketing" => Ok(Self::Sales),
            "operations-performance" => Ok(Self::Operations),
            _ => Err(StatusCode::NOT_FOUND),
        }
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Sales => "sales-marketing",
            Self::Operations => "operations-performance",
        }
    }

    pub(crate) fn chat_soul(self) -> &'static str {
        match self {
            Self::Sales => include_str!("../../rooms/sales-marketing/prompts/chat-soul.md"),
            Self::Operations => include_str!("../../rooms/operations-performance/prompts/chat-soul.md"),
        }
    }

    pub(crate) fn chat_fixture(self) -> Result<Value, StatusCode> {
        let report = self.read_fixture(
            true,
            include_str!("../../rooms/operations-performance/fixtures/derived/lengkap.json"),
        )?;
        if matches!(self, Self::Operations) && !report["derived"].is_object() {
            return Err(StatusCode::SERVICE_UNAVAILABLE);
        }
        Ok(report)
    }

    fn read_fixture(self, fixture_on: bool, operations_bundled: &str) -> Result<Value, StatusCode> {
        match self {
            Self::Sales => Self::sales_fixture().map(|fixture| fixture.report),
            Self::Operations => operations_report(
                fixture_on,
                env::var_os(OPERATIONS_FIXTURE_FILE).as_deref(),
                operations_bundled,
            ),
        }
    }

    pub(crate) fn sales_fixture() -> Result<SalesFixture, StatusCode> {
        let mut report: Value = serde_json::from_str(include_str!("../fixtures/hermes-sales-report.json"))
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let original = report["report"].as_str().ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
        let (snapshot_at, booking_pace) = sales_production::fixture_report()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        report["report"] = json!(format!("{original}\n\n{booking_pace}"));
        Ok(SalesFixture { report, snapshot_at })
    }
}

/// Data resmi Operations belum boleh dibaca sebelum pemilik proses menjawab Issue #10.
pub(crate) const OPERATIONS_UNAVAILABLE: &str = "Data Operations belum tersedia. Persetujuan membaca sumber resmi masih menunggu pemilik proses.";

pub(crate) fn fixture_enabled() -> bool {
    env::var("GRUN_HERMES_FIXTURE").as_deref() == Ok("1")
}

pub(crate) fn authorize_room(room: &str, headers: &HeaderMap) -> Result<Room, StatusCode> {
    let room = Room::parse(room)?;
    let sales = env::var("GRUN_HERMES_SALES_TOKEN").unwrap_or_default();
    let operations = env::var("GRUN_HERMES_OPERATIONS_TOKEN").unwrap_or_default();
    authorize(room, headers, &sales, &operations)?;
    Ok(room)
}

fn authorize(room: Room, headers: &HeaderMap, sales: &str, operations: &str) -> Result<(), StatusCode> {
    if sales.len() < 32 || operations.len() < 32 || sales == operations {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    let expected = match room {
        Room::Sales => sales,
        Room::Operations => operations,
    };
    let presented = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or_default();
    if !bool::from(presented.as_bytes().ct_eq(expected.as_bytes())) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    Ok(())
}

// The file named by the env is read only in fixture mode; otherwise the bundled fixture is used.
fn operations_report(fixture_on: bool, file: Option<&OsStr>, bundled: &str) -> Result<Value, StatusCode> {
    match file {
        Some(path) if fixture_on => operations_fixture_file(path.as_ref()),
        _ => serde_json::from_str(bundled).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR),
    }
}

fn operations_fixture_file(path: &FsPath) -> Result<Value, StatusCode> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(MAX_REPORT_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if bytes.len() as u64 > MAX_REPORT_BYTES {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    if value["room"] != "operations-performance" || value["synthetic"] != true {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    Ok(value)
}

fn published_report() -> Result<Value> {
    let id = env::var("GRUN_HERMES_SALES_REPORT_ID").context("ID laporan belum dikonfigurasi")?;
    let drive = CompanyDrive::connect(&reporting::credential_path()?)?;
    let (title, url, report) = drive.read_published(&id)?;
    ensure!(report.len() as u64 <= MAX_REPORT_BYTES, "Laporan terlalu panjang");
    Ok(json!({"room":"sales-marketing","title":title,"source":url,"report":report}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const BUNDLED: &str = r#"{"room":"operations-performance","title":"bundled"}"#;

    fn file(contents: &[u8]) -> tempfile::NamedTempFile {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(contents).unwrap();
        f
    }

    fn run(fixture_on: bool, f: &tempfile::NamedTempFile) -> Result<Value, StatusCode> {
        operations_report(fixture_on, Some(f.path().as_os_str()), BUNDLED)
    }

    #[test]
    fn without_env_the_bundled_fixture_is_used() {
        assert_eq!(operations_report(true, None, BUNDLED).unwrap()["title"], "bundled");
        assert_eq!(operations_report(false, None, BUNDLED).unwrap()["title"], "bundled");
    }

    #[test]
    fn valid_file_is_served_in_fixture_mode() {
        let f = file(br#"{"room":"operations-performance","synthetic":true,"title":"from file"}"#);
        assert_eq!(run(true, &f).unwrap()["title"], "from file");
    }

    #[test]
    fn file_is_ignored_outside_fixture_mode() {
        let f = file(b"not json");
        assert_eq!(run(false, &f).unwrap()["title"], "bundled");
    }

    #[test]
    fn wrong_room_is_unavailable() {
        let f = file(br#"{"room":"sales-marketing","synthetic":true}"#);
        assert_eq!(run(true, &f), Err(StatusCode::SERVICE_UNAVAILABLE));
    }

    #[test]
    fn file_over_32_kib_is_unavailable() {
        let pad = "x".repeat(MAX_REPORT_BYTES as usize);
        let f = file(format!(r#"{{"room":"operations-performance","synthetic":true,"pad":"{pad}"}}"#).as_bytes());
        assert_eq!(run(true, &f), Err(StatusCode::SERVICE_UNAVAILABLE));
    }

    #[test]
    fn broken_json_is_unavailable() {
        assert_eq!(run(true, &file(b"{\"room\": ")), Err(StatusCode::SERVICE_UNAVAILABLE));
    }

    #[test]
    fn synthetic_must_be_true() {
        for body in [
            &br#"{"room":"operations-performance","synthetic":false}"#[..],
            &br#"{"room":"operations-performance"}"#[..],
            &br#"{"room":"operations-performance","synthetic":"true"}"#[..],
        ] {
            assert_eq!(run(true, &file(body)), Err(StatusCode::SERVICE_UNAVAILABLE));
        }
    }

    #[test]
    fn missing_file_is_unavailable() {
        let missing = Some(OsStr::new("/nonexistent/ops-fixture.json"));
        assert_eq!(operations_report(true, missing, BUNDLED), Err(StatusCode::SERVICE_UNAVAILABLE));
    }

    #[test]
    fn sales_token_cannot_read_operations() {
        let (sales, ops) = ("s".repeat(40), "o".repeat(40));
        let bearer = |t: &str| {
            let mut h = HeaderMap::new();
            h.insert("authorization", format!("Bearer {t}").parse().unwrap());
            h
        };
        assert_eq!(authorize(Room::Operations, &bearer(&sales), &sales, &ops), Err(StatusCode::UNAUTHORIZED));
        assert_eq!(authorize(Room::Operations, &HeaderMap::new(), &sales, &ops), Err(StatusCode::UNAUTHORIZED));
        assert_eq!(authorize(Room::Operations, &bearer(&ops), &sales, &ops), Ok(()));
        assert_eq!(authorize(Room::Sales, &bearer(&ops), &sales, &ops), Err(StatusCode::UNAUTHORIZED));
        assert_eq!(authorize(Room::Sales, &bearer(&sales), &sales, &ops), Ok(()));
    }
}
