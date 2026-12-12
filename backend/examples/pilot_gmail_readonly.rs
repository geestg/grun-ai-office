//! Baca satu pesan sintetis di Inbox. Masukkan access token gmail.readonly melalui stdin.
#[allow(dead_code)]
#[path = "pilot_drive.rs"]
mod google;

use anyhow::{Context, Result, ensure};
use base64::{
    Engine,
    engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD},
};
use google::Drive;
use reqwest::Url;
use serde_json::{Value, json};
use std::io::{self, Read};

const API: &str = "https://gmail.googleapis.com/gmail/v1/users/me/messages";
const SCOPE: &str = "https://www.googleapis.com/auth/gmail.readonly";
const SUBJECT: &str = "GRUN-AI-OFFICE-PILOT-20261207";
const MARKER: &str = "GRUN-PILOT-SYNTHETIC";

fn request(token: &str, method: &str, url: &str, action: &str) -> Result<Value> {
    let response = Drive::request_with_token(method, url, None, Some(token))?;
    ensure!(
        response.status == 200,
        "Google HTTP {} saat {action}. Periksa token dan akses Gmail pilot.",
        response.status
    );
    response.json(action)
}

fn is_unread(message: &Value) -> Result<bool> {
    let labels = message["labelIds"]
        .as_array()
        .context("Label pesan tidak tersedia.")?;
    Ok(labels.iter().any(|label| label == "UNREAD"))
}

fn pilot_subject(message: &Value) -> Result<()> {
    ensure!(
        message["payload"]["headers"]
            .as_array()
            .is_some_and(|headers| headers.iter().any(|header| {
                header["name"]
                    .as_str()
                    .is_some_and(|name| name.eq_ignore_ascii_case("subject"))
                    && header["value"] == SUBJECT
            })),
        "Subjek pesan tidak cocok dengan penanda pilot."
    );
    Ok(())
}

fn synthetic_body(part: &Value) -> bool {
    let is_plain_text =
        part["mimeType"] == "text/plain" && part["filename"].as_str().is_none_or(str::is_empty);
    if is_plain_text && let Some(data) = part["body"]["data"].as_str() {
        return URL_SAFE_NO_PAD
            .decode(data)
            .or_else(|_| URL_SAFE.decode(data))
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .is_some_and(|text| text.lines().any(|line| line.trim() == MARKER));
    }
    part["parts"]
        .as_array()
        .is_some_and(|parts| parts.iter().any(synthetic_body))
}

fn main() -> Result<()> {
    let mut supplied = String::new();
    io::stdin()
        .lock()
        .take(8193)
        .read_to_string(&mut supplied)?;
    let token = supplied.trim();
    ensure!(
        supplied.len() <= 8192
            && !token.is_empty()
            && token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~+/=".contains(&b)),
        "Masukkan access token Gmail melalui stdin."
    );
    let scope = request(
        token,
        "POST",
        "https://oauth2.googleapis.com/tokeninfo",
        "memeriksa scope OAuth",
    )?;
    ensure!(
        scope["scope"]
            .as_str()
            .is_some_and(|scopes| scopes.split_whitespace().eq([SCOPE])),
        "Gunakan access token yang hanya memiliki scope gmail.readonly."
    );

    let search = Url::parse_with_params(
        API,
        [
            ("labelIds", "INBOX"),
            ("q", &format!("subject:\"{SUBJECT}\"")),
            ("maxResults", "2"),
        ],
    )?;
    let result = request(token, "GET", search.as_str(), "mencari pesan sintetis")?;
    let messages = result["messages"]
        .as_array()
        .context("Pesan sintetis belum ada di Inbox.")?;
    ensure!(
        messages.len() == 1 && result["nextPageToken"].is_null(),
        "Diperlukan tepat satu pesan pilot di Inbox."
    );
    let id = messages[0]["id"]
        .as_str()
        .filter(|id| google::valid_id(id))
        .context("ID pesan tidak valid.")?;

    let metadata = format!("{API}/{id}?format=metadata&metadataHeaders=Subject");
    let before = request(token, "GET", &metadata, "memeriksa status awal")?;
    pilot_subject(&before)?;
    ensure!(
        is_unread(&before)?,
        "Tandai pesan pilot belum dibaca di Gmail sebelum menguji."
    );
    let full = request(
        token,
        "GET",
        &format!("{API}/{id}?format=full"),
        "membaca pesan pilot",
    )?;
    let after = request(token, "GET", &metadata, "memeriksa status akhir")?;
    ensure!(
        is_unread(&after)?,
        "Status belum dibaca berubah selama uji."
    );
    ensure!(
        synthetic_body(&full["payload"]),
        "Isi pesan tidak memuat penanda sintetis pada bagian teks."
    );
    println!(
        "{}",
        json!({"status":"gmail_readonly_verified","unread_before":true,"unread_after":true})
    );
    Ok(())
}
