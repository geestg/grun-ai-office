use crate::{company_drive::CompanyDrive, reporting};
use anyhow::{Context, Result, ensure};
use axum::{
    Json,
    extract::Path,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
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

fn bundled(room: &str) -> Result<&'static str, StatusCode> {
    match room {
        "sales-marketing" => Ok(include_str!("../fixtures/hermes-sales-report.json")),
        "operations-performance" => Ok(include_str!("../fixtures/hermes-operations-report.json")),
        _ => Err(StatusCode::NOT_FOUND),
    }
}

fn fixture_mode() -> bool {
    env::var("GRUN_HERMES_FIXTURE").as_deref() == Ok("1")
}

/// The report Hermes would read in fixture mode, for the office floors in the browser.
/// It never reads company data: outside fixture mode the room is unavailable.
pub fn fixture_report(room: &str) -> Result<Value, StatusCode> {
    let fixture = bundled(room)?;
    if !fixture_mode() {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    if room == "operations-performance" {
        return operations_report(true, env::var_os(OPERATIONS_FIXTURE_FILE).as_deref(), fixture);
    }
    serde_json::from_str(fixture).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
}

async fn read(room: &str, headers: &HeaderMap) -> Result<Value, StatusCode> {
    let fixture = bundled(room)?;
    let sales = env::var("GRUN_HERMES_SALES_TOKEN").unwrap_or_default();
    let operations = env::var("GRUN_HERMES_OPERATIONS_TOKEN").unwrap_or_default();
    authorize(room, headers, &sales, &operations)?;
    let fixture_on = fixture_mode();
    // The fixture file applies only to the Operations room, and only when GRUN_HERMES_FIXTURE=1.
    if room == "operations-performance" {
        return operations_report(fixture_on, env::var_os(OPERATIONS_FIXTURE_FILE).as_deref(), fixture);
    }
    if fixture_on {
        return serde_json::from_str(fixture).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR);
    }
    tokio::task::spawn_blocking(published_report)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
}

fn authorize(room: &str, headers: &HeaderMap, sales: &str, operations: &str) -> Result<(), StatusCode> {
    if sales.len() < 32 || operations.len() < 32 || sales == operations {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    let expected = if room == "sales-marketing" { sales } else { operations };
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
        assert_eq!(authorize("operations-performance", &bearer(&sales), &sales, &ops), Err(StatusCode::UNAUTHORIZED));
        assert_eq!(authorize("operations-performance", &HeaderMap::new(), &sales, &ops), Err(StatusCode::UNAUTHORIZED));
        assert_eq!(authorize("operations-performance", &bearer(&ops), &sales, &ops), Ok(()));
        assert_eq!(authorize("sales-marketing", &bearer(&ops), &sales, &ops), Err(StatusCode::UNAUTHORIZED));
        assert_eq!(authorize("sales-marketing", &bearer(&sales), &sales, &ops), Ok(()));
    }
}
