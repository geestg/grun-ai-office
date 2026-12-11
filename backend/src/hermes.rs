use crate::{company_drive::CompanyDrive, reporting};
use anyhow::{Context, Result, ensure};
use axum::{
    Json,
    extract::Path,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use std::env;
use subtle::ConstantTimeEq;

pub async fn report(Path(room): Path<String>, headers: HeaderMap) -> Response {
    match read(&room, &headers).await {
        Ok(value) => Json(value).into_response(),
        Err(status) => (status, Json(json!({"error": status.canonical_reason()}))).into_response(),
    }
}

async fn read(room: &str, headers: &HeaderMap) -> Result<Value, StatusCode> {
    let fixture = match room {
        "sales-marketing" => include_str!("../fixtures/hermes-sales-report.json"),
        "operations-performance" => include_str!("../fixtures/hermes-operations-report.json"),
        _ => return Err(StatusCode::NOT_FOUND),
    };
    let sales = env::var("GRUN_HERMES_SALES_TOKEN").unwrap_or_default();
    let operations = env::var("GRUN_HERMES_OPERATIONS_TOKEN").unwrap_or_default();
    if sales.len() < 32 || operations.len() < 32 || sales == operations {
        return Err(StatusCode::SERVICE_UNAVAILABLE);
    }
    let sales_room = room == "sales-marketing";
    let expected = if sales_room { &sales } else { &operations };
    let presented = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or_default();
    if !bool::from(presented.as_bytes().ct_eq(expected.as_bytes())) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    if !sales_room || env::var("GRUN_HERMES_FIXTURE").as_deref() == Ok("1") {
        return serde_json::from_str(fixture).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR);
    }
    tokio::task::spawn_blocking(published_report)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)
}

fn published_report() -> Result<Value> {
    let id = env::var("GRUN_HERMES_SALES_REPORT_ID").context("ID laporan belum dikonfigurasi")?;
    let drive = CompanyDrive::connect(&reporting::credential_path()?)?;
    let (title, url, report) = drive.read_published(&id)?;
    ensure!(report.len() <= 32 * 1024, "Laporan terlalu panjang");
    Ok(json!({"room":"sales-marketing","title":title,"source":url,"report":report}))
}
