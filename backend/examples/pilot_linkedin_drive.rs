//! Jalankan dari root repo setelah menyetel WINDSOR_API_KEY,
//! GRUN_LINKEDIN_DRIVE_ROOT_ID dan GRUN_DRIVE_ACCESS_TOKEN.
//! cargo run --locked --manifest-path backend/Cargo.toml --example pilot_linkedin_drive -- 2026-12-01 2026-12-03

#[allow(dead_code)]
#[path = "pilot_drive.rs"]
mod drive;
#[path = "pilot_linkedin.rs"]
mod linkedin;
#[path = "pilot_linkedin_report.rs"]
mod report;

use anyhow::{Context, Result, ensure};
use chrono::NaiveDate;
use drive::{API, Drive, FOLDER_MIME, MAX_HTML_BYTES, TOKEN_ENV, UPLOAD, valid_id};
use fs2::FileExt;
use reqwest::Url;
use serde_json::{Value, json};
use std::{collections::BTreeMap, env, fs, fs::OpenOptions, io::ErrorKind, path::Path};

const CHANNEL: &str = "LinkedIn Organic";
const HTML_MIME: &str = "text/html";
const FIELDS: &str =
    "id,name,mimeType,parents,trashed,webViewLink,capabilities(canAddChildren,canModifyContent)";
const DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive";

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let [start, end] = args.as_slice() else {
        anyhow::bail!("Berikan TANGGAL_AWAL dan TANGGAL_AKHIR (YYYY-MM-DD).");
    };
    let period_start = NaiveDate::parse_from_str(start, "%Y-%m-%d")?;
    let year = period_start.format("%Y").to_string();
    let month = period_start.format("%Y-%m").to_string();
    let period = format!("{start} s.d. {end}");

    dotenvy::dotenv().ok();
    let root = env::var("GRUN_LINKEDIN_DRIVE_ROOT_ID")
        .context("Isi GRUN_LINKEDIN_DRIVE_ROOT_ID dengan ID folder pilot.")?;
    ensure!(valid_id(&root), "ID folder pilot tidak valid.");
    let token =
        env::var(TOKEN_ENV).context("Siapkan access token melalui GRUN_DRIVE_ACCESS_TOKEN.")?;
    ensure!(
        !token.is_empty()
            && token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~+/=".contains(&b)),
        "Format access token Google tidak valid."
    );
    let drive = Drive { token: &token };
    let info = drive
        .request("POST", "https://oauth2.googleapis.com/tokeninfo", None)?
        .json("memeriksa cakupan token Google")?;
    ensure!(
        info["scope"]
            .as_str()
            .unwrap_or_default()
            .split_whitespace()
            .any(|scope| scope == DRIVE_SCOPE),
        "Pilot memerlukan scope drive agar pencarian mencakup folder dan file yang dibuat sebelumnya."
    );
    let root_file = drive
        .request("GET", &format!("{API}/{root}?fields={FIELDS}"), None)?
        .json("membuka folder tujuan pilot")?;
    ensure!(
        root_file["id"] == root
            && root_file["mimeType"] == FOLDER_MIME
            && root_file["trashed"] == false
            && root_file["capabilities"]["canAddChildren"] == true,
        "Folder tujuan pilot tidak aktif atau akun tidak dapat menambahkan file."
    );

    let ids = report::PAGES.map(|page| page.0).join(",");
    let snapshot = serde_json::from_value(linkedin::run(start, end, &ids)?)?;
    let reports = report::render_reports(&snapshot)?;

    let state_path = Path::new("data/pilot-linkedin-drive-state.json");
    fs::create_dir_all("data")?;
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open("data/pilot-linkedin-drive.lock")?;
    FileExt::lock_exclusive(&lock)?;
    let mut ids: BTreeMap<String, String> = match fs::read(state_path) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).context("Status ID Drive lokal tidak valid.")?
        }
        Err(error) if error.kind() == ErrorKind::NotFound => BTreeMap::new(),
        Err(error) => return Err(error.into()),
    };

    let mut destinations = Vec::new();
    for ((_, page, _), (filename, html)) in report::PAGES.into_iter().zip(reports) {
        let mut parent = root.clone();
        for part in [CHANNEL, page, &year, &month, &period] {
            parent = find_or_create_folder(&drive, &parent, part, &mut ids, state_path)
                .with_context(|| format!("Gagal menyiapkan folder {page} / {part}."))?;
        }
        let existing = find_child(&drive, &parent, &filename, HTML_MIME)?;
        if let Some(file) = &existing {
            ensure!(
                file["capabilities"]["canModifyContent"] == true,
                "Akun tidak dapat memperbarui {filename}."
            );
        }
        destinations.push((page, parent, filename, html, existing));
    }

    for (page, parent, filename, html, existing) in destinations {
        let file = write_report(
            &drive,
            &parent,
            &filename,
            html.as_bytes(),
            existing,
            &mut ids,
            state_path,
        )
        .with_context(|| format!("Gagal menyimpan laporan {page}."))?;
        println!(
            "{}",
            serde_json::to_string(&json!({
                "status": "verified", "page": page, "file_id": file_id(&file)?,
                "web_view_link": file["webViewLink"], "verified_bytes": html.len()
            }))?
        );
    }
    Ok(())
}

fn file_id(file: &Value) -> Result<&str> {
    file["id"]
        .as_str()
        .filter(|id| valid_id(id))
        .context("ID Drive tidak valid.")
}

fn verify_child(file: &Value, parent: &str, name: &str, mime: &str) -> Result<()> {
    file_id(file)?;
    ensure!(
        file["name"] == name
            && file["mimeType"] == mime
            && file["trashed"] == false
            && file["parents"]
                .as_array()
                .is_some_and(|parents| parents.iter().any(|p| p == parent)),
        "Nama, jenis, atau lokasi item Drive tidak sesuai untuk {name}."
    );
    Ok(())
}

fn find_child(drive: &Drive<'_>, parent: &str, name: &str, mime: &str) -> Result<Option<Value>> {
    let name_query = name.replace('\\', "\\\\").replace('\'', "\\'");
    let query = format!("'{parent}' in parents and name = '{name_query}' and trashed = false");
    let mut url = Url::parse(API)?;
    url.query_pairs_mut().extend_pairs([
        ("q", query.as_str()),
        ("pageSize", "100"),
        (
            "fields",
            &format!("nextPageToken,incompleteSearch,files({FIELDS})"),
        ),
    ]);
    let result = drive
        .request("GET", url.as_str(), None)?
        .json("mencari item di folder Drive")?;
    let files = result["files"]
        .as_array()
        .context("Drive tidak mengembalikan daftar item.")?;
    ensure!(
        result["nextPageToken"].is_null() && result["incompleteSearch"] != true && files.len() <= 1,
        "Pencarian Drive tidak lengkap atau ada beberapa item bernama {name}."
    );
    let Some(file) = files.first() else {
        return Ok(None);
    };
    verify_child(file, parent, name, mime)?;
    Ok(Some(file.clone()))
}

fn reserved_id(
    drive: &Drive<'_>,
    parent: &str,
    name: &str,
    ids: &mut BTreeMap<String, String>,
    state: &Path,
) -> Result<String> {
    let key = format!("{parent}/{name}");
    if let Some(id) = ids.get(&key) {
        ensure!(valid_id(id), "ID cadangan Drive tidak valid.");
        return Ok(id.clone());
    }
    let id = drive.reserve_id()?;
    ids.insert(key, id.clone());
    drive::save_state(state, ids)?;
    Ok(id)
}

fn find_or_create_folder(
    drive: &Drive<'_>,
    parent: &str,
    name: &str,
    ids: &mut BTreeMap<String, String>,
    state: &Path,
) -> Result<String> {
    if let Some(file) = find_child(drive, parent, name, FOLDER_MIME)? {
        return Ok(file_id(&file)?.to_owned());
    }
    let id = reserved_id(drive, parent, name, ids, state)?;
    let body = serde_json::to_vec(
        &json!({"id":id,"name":name,"mimeType":FOLDER_MIME,"parents":[parent]}),
    )?;
    let folder = drive.create_or_get(API, &id, ("application/json", &body))?;
    verify_child(&folder, parent, name, FOLDER_MIME)?;
    Ok(id)
}

fn write_report(
    drive: &Drive<'_>,
    parent: &str,
    name: &str,
    html: &[u8],
    existing: Option<Value>,
    ids: &mut BTreeMap<String, String>,
    state: &Path,
) -> Result<Value> {
    ensure!(
        html.len() <= MAX_HTML_BYTES && html.starts_with(b"<!doctype html>"),
        "Ukuran atau format HTML tidak valid."
    );
    let file = if let Some(existing) = existing {
        let id = file_id(&existing)?;
        drive
            .request(
                "PATCH",
                &format!("{UPLOAD}/{id}?uploadType=media&fields={FIELDS}"),
                Some(("text/html; charset=UTF-8", html)),
            )?
            .json("memperbarui isi laporan Drive")?
    } else {
        let id = reserved_id(drive, parent, name, ids, state)?;
        let boundary = format!("grun-{}", uuid::Uuid::new_v4().simple());
        let metadata = json!({"id":id,"name":name,"mimeType":HTML_MIME,"parents":[parent]});
        let mut body = format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n--{boundary}\r\nContent-Type: text/html; charset=UTF-8\r\n\r\n").into_bytes();
        body.extend_from_slice(html);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        drive.create_or_get(
            &format!("{UPLOAD}?uploadType=multipart"),
            &id,
            (&format!("multipart/related; boundary={boundary}"), &body),
        )?
    };
    verify_child(&file, parent, name, HTML_MIME)?;
    let id = file_id(&file)?;
    let received = drive
        .request("GET", &format!("{API}/{id}?alt=media"), None)?
        .checked("memverifikasi isi laporan")?;
    ensure!(
        received == html,
        "Isi laporan Drive tidak cocok. Ulangi perintah untuk memperbarui menggunakan ID yang sama."
    );
    Ok(file)
}
