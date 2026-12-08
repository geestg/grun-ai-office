//! Jalankan dari root repo setelah menyetel WINDSOR_API_KEY,
//! GRUN_LINKEDIN_DRIVE_ROOT_ID dan kredensial OAuth Google.
//! cargo run --locked --manifest-path backend/Cargo.toml --example pilot_linkedin_drive -- 2026-12-01 2026-12-03

#[allow(dead_code)]
#[path = "pilot_drive.rs"]
mod drive;
#[path = "pilot_linkedin.rs"]
mod linkedin;
#[path = "pilot_linkedin_report.rs"]
mod report;

use anyhow::{Context, Result, bail, ensure};
use chrono::NaiveDate;
use drive::{API, Drive, FOLDER_MIME, MAX_HTML_BYTES, TOKEN_ENV, UPLOAD, valid_id};
use fs2::FileExt;
use reqwest::Url;
use serde_json::{Value, json};
use std::{collections::BTreeMap, env, fs, fs::OpenOptions, io::ErrorKind, path::Path};

const CHANNEL: &str = "LinkedIn Organic";
const HTML_MIME: &str = "text/html";
const FIELDS: &str = "id,name,mimeType,parents,trashed,webViewLink,sha256Checksum,capabilities(canAddChildren,canModifyContent)";
const DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive";

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let (dry_run, snapshot_path, args) = match args.as_slice() {
        [mode, flag, path, rest @ ..] if mode == "--dry-run" && flag == "--snapshot" => {
            (true, Some(path), rest)
        }
        [mode, rest @ ..] if mode == "--dry-run" => (true, None, rest),
        rest => (false, None, rest),
    };
    let dates = match args {
        [option] if option == "--check-auth" && !dry_run => None,
        [start, end] => {
            let period_start = NaiveDate::parse_from_str(start, "%Y-%m-%d")?;
            let period_end = NaiveDate::parse_from_str(end, "%Y-%m-%d")?;
            ensure!(
                period_start <= period_end,
                "Tanggal awal melampaui tanggal akhir."
            );
            Some((start, end, period_start))
        }
        _ => anyhow::bail!(
            "Gunakan --check-auth atau berikan TANGGAL_AWAL dan TANGGAL_AKHIR (YYYY-MM-DD)."
        ),
    };

    let prepared = if let Some((start, end, _)) = dates {
        if dry_run {
            println!(
                "{}",
                json!({"status":"processing","start":start,"end":end,"timezone":"UTC"})
            );
        }
        let ids = report::PAGES.map(|page| page.0).join(",");
        let snapshot: report::Snapshot = match snapshot_path {
            Some(path) => serde_json::from_reader(fs::File::open(path)?)
                .context("Snapshot Windsor tidak valid.")?,
            None => serde_json::from_value(linkedin::run(start, end, &ids)?)?,
        };
        let reports = report::render_period(&snapshot, start, end)?;
        Some((snapshot, reports))
    } else {
        None
    };

    dotenvy::dotenv().ok();
    let root = env::var("GRUN_LINKEDIN_DRIVE_ROOT_ID")
        .context("Isi GRUN_LINKEDIN_DRIVE_ROOT_ID dengan ID folder pilot.")?;
    ensure!(valid_id(&root), "ID folder pilot tidak valid.");
    let require_refresh =
        dates.is_none() || env::var("GRUN_GOOGLE_REQUIRE_REFRESH").as_deref() == Ok("1");
    let token = access_token(require_refresh)?;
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

    let Some((start, end, period_start)) = dates else {
        println!(
            "{}",
            serde_json::to_string(&json!({
                "status": "drive_auth_verified",
            "auth_mode": "oauth_refresh",
                "folder_id": root,
            }))?
        );
        return Ok(());
    };
    let year = period_start.format("%Y").to_string();
    let month = period_start.format("%Y-%m").to_string();
    let period = format!("{start} s.d. {end}");

    let (snapshot, reports) = prepared.context("Laporan belum dirender.")?;
    if dry_run {
        for ((account, page, _), (filename, _)) in report::PAGES.into_iter().zip(&reports) {
            let mut parent = Some(root.clone());
            for part in [CHANNEL, page, &year, &month, &period] {
                parent = match parent {
                    Some(id) => find_child(&drive, &id, part, FOLDER_MIME)?
                        .as_ref()
                        .map(file_id)
                        .transpose()?
                        .map(str::to_owned),
                    None => break,
                };
            }
            let existing = match parent {
                Some(id) => find_report(&drive, &id, filename)?,
                None => None,
            };
            let (total, dates) = snapshot.coverage(account)?;
            println!(
                "{}",
                json!({
                    "status": "dry_run", "page": page, "account_id": account,
                    "start": start, "end": end, "timezone": "UTC", "dates": dates,
                    "organic_impressions": total, "filename": filename,
                    "folder_id": root, "path": [CHANNEL, page, &year, &month, &period],
                    "action": if existing.is_some() { "update_existing_by_id" } else { "create" },
                    "file_id": existing.as_ref().map(file_id).transpose()?,
                    "drive_sha256": existing.as_ref().and_then(|file| file["sha256Checksum"].as_str()),
                })
            );
        }
        return Ok(());
    }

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
        let existing = find_report(&drive, &parent, &filename)?;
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

fn access_token(require_refresh: bool) -> Result<String> {
    if !require_refresh && let Ok(token) = env::var(TOKEN_ENV) {
        validate_token(&token)?;
        return Ok(token);
    }

    let configured = |name| {
        env::var(name)
            .ok()
            .filter(|value| !value.trim().is_empty())
            .with_context(|| {
                format!("Isi {name} untuk OAuth offline atau gunakan {TOKEN_ENV} untuk uji manual.")
            })
    };
    let client_id = configured("GRUN_GOOGLE_CLIENT_ID")?;
    let client_secret = configured("GRUN_GOOGLE_CLIENT_SECRET")?;
    let refresh_token = configured("GRUN_GOOGLE_REFRESH_TOKEN")?;
    let body = reqwest::Url::parse_with_params(
        "https://oauth2.googleapis.com/token",
        [
            ("client_id", client_id.as_str()),
            ("client_secret", client_secret.as_str()),
            ("refresh_token", refresh_token.as_str()),
            ("grant_type", "refresh_token"),
        ],
    )?;
    let form = body.query().context("Form OAuth Google tidak tersedia.")?;
    let response = Drive::request_with_token(
        "POST",
        "https://oauth2.googleapis.com/token",
        Some(("application/x-www-form-urlencoded", form.as_bytes())),
        None,
    )?;
    if response.status == 400 || response.status == 401 {
        let reason = serde_json::from_slice::<Value>(&response.body)
            .ok()
            .and_then(|value| value["error"].as_str().map(str::to_owned));
        match reason.as_deref() {
            Some("invalid_grant") => {
                bail!("Refresh token Google tidak berlaku. Otorisasi ulang akun pilot.")
            }
            Some("invalid_client") => {
                bail!("OAuth client Google ditolak. Periksa client ID dan client secret.")
            }
            _ => bail!("Google menolak pertukaran refresh token. Periksa konfigurasi OAuth pilot."),
        }
    }
    let reply = response.json("memperbarui access token Google")?;
    let token = reply["access_token"]
        .as_str()
        .context("Google tidak mengembalikan access token.")?;
    validate_token(token)?;
    Ok(token.to_owned())
}

fn validate_token(token: &str) -> Result<()> {
    ensure!(
        !token.is_empty()
            && token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~+/=".contains(&b)),
        "Format access token Google tidak valid."
    );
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

fn find_report(drive: &Drive<'_>, parent: &str, name: &str) -> Result<Option<Value>> {
    let file = find_child(drive, parent, name, HTML_MIME)?;
    if let Some(file) = &file {
        ensure!(
            file["capabilities"]["canModifyContent"] == true,
            "Akun tidak dapat memperbarui {name}."
        );
    }
    Ok(file)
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
