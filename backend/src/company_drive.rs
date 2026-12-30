use anyhow::{Context, Result, ensure};
use chrono::{DateTime, FixedOffset};
use fs2::FileExt;
use grun_ai_office::drive_transport::{API, Drive, FOLDER_MIME, Response, UPLOAD, valid_id};
use reqwest::Url;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tempfile::NamedTempFile;
use uuid::Uuid;

const SHARED_DRIVE: &str = "20 · Sales & Marketing";
const GOOGLE: &str = "https://www.googleapis.com/drive/v3";
const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";

#[derive(Deserialize)]
struct Credentials {
    client_id: String,
    client_secret: String,
    refresh_token: String,
    account: String,
}

pub struct CompanyDrive {
    token: String,
    drive_id: String,
    account: String,
    state_dir: PathBuf,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub id: String,
    pub name: String,
    pub mime_type: String,
}

impl CompanyDrive {
    pub fn connect(credentials: &Path) -> Result<Self> {
        let credential_file = fs::File::open(credentials)
            .context("Kredensial OAuth Drive perusahaan belum dapat dibuka.")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            ensure!(
                credential_file.metadata()?.permissions().mode() & 0o077 == 0,
                "Batasi izin berkas OAuth perusahaan ke pemilik (0600)."
            );
        }
        let credential: Credentials = serde_json::from_reader(credential_file)
            .context("Format konfigurasi OAuth Drive perusahaan tidak valid.")?;
        let form = Url::parse_with_params(
            TOKEN_URL,
            [
                ("client_id", credential.client_id.as_str()),
                ("client_secret", credential.client_secret.as_str()),
                ("refresh_token", credential.refresh_token.as_str()),
                ("grant_type", "refresh_token"),
            ],
        )?;
        let body = form.query().context("Form OAuth perusahaan kosong.")?;
        let reply = Drive::request_with_token(
            "POST",
            TOKEN_URL,
            Some(("application/x-www-form-urlencoded", body.as_bytes())),
            None,
        )?
        .json("memperbarui OAuth perusahaan")?;
        let token = reply["access_token"]
            .as_str()
            .context("Google tidak mengembalikan access token.")?;
        ensure!(
            token
                .bytes()
                .all(|b| b.is_ascii_graphic() && b != b'"' && b != b'\\'),
            "Format access token tidak valid."
        );
        let api = Drive { token };
        let about = get(
            &api,
            &format!("{GOOGLE}/about"),
            &[("fields", "user(emailAddress)")],
        )?
        .json("memeriksa identitas akun dengan Drive about.get")?;
        ensure!(
            about["user"]["emailAddress"]
                .as_str()
                .is_some_and(|email| email.eq_ignore_ascii_case(&credential.account)),
            "Drive about.get tidak mengonfirmasi identitas perusahaan."
        );
        let query = format!("name = '{SHARED_DRIVE}'");
        let drives = list_pages(
            &api,
            &format!("{GOOGLE}/drives"),
            "drives",
            &[("q", &query), ("fields", "nextPageToken,drives(id,name)")],
        )?;
        ensure!(
            drives.len() == 1,
            "Shared Drive Sales & Marketing tidak memiliki satu kecocokan. Periksa keanggotaan akun perusahaan."
        );
        let drive_id = checked_id(&drives[0]["id"])?.to_owned();
        Ok(Self {
            token: token.into(),
            drive_id,
            account: credential.account,
            state_dir: credentials
                .parent()
                .context("Lokasi OAuth perusahaan tidak valid.")?
                .to_owned(),
        })
    }

    /// Rentang beberapa tab sebagai CSV beserta waktu ubah terakhir. Sheet harus berada di Shared Drive yang sama.
    pub fn sheet<const N: usize>(&self, id: &str, tabs: [(u32, &str); N]) -> Result<(DateTime<FixedOffset>, [String; N])> {
        ensure!(valid_id(id), "ID Google Sheets tidak valid.");
        let file = get(
            &self.api(),
            &format!("{API}/{id}"),
            &[("supportsAllDrives", "true"), ("fields", "driveId,mimeType,modifiedTime,trashed")],
        )?
        .json("memeriksa Google Sheets")?;
        ensure!(
            file["driveId"] == self.drive_id && file["trashed"] == false && file["mimeType"] == "application/vnd.google-apps.spreadsheet",
            "Google Sheets ini bukan berkas aktif di Shared Drive Sales & Marketing."
        );
        let modified = file["modifiedTime"].as_str().context("Waktu ubah Google Sheets tidak tersedia.")?.parse()?;
        let read = |(gid, range): (u32, &str)| -> Result<String> {
            let gid = gid.to_string();
            let url = Url::parse_with_params(
                &format!("https://docs.google.com/spreadsheets/d/{id}/export"),
                [("format", "csv"), ("gid", gid.as_str()), ("range", range)],
            )?;
            String::from_utf8(self.api().download(url.as_str())?.checked("membaca Google Sheets")?).context("Isi Google Sheets bukan UTF-8.")
        };
        let read = &read;
        let texts = std::thread::scope(|scope| {
            tabs.map(|tab| scope.spawn(move || read(tab))).map(|job| job.join().expect("pembaca Google Sheets"))
        });
        let texts: Vec<_> = texts.into_iter().collect::<Result<_>>()?;
        Ok((modified, texts.try_into().expect("jumlah tab tetap")))
    }

    fn api(&self) -> Drive<'_> {
        Drive { token: &self.token }
    }

    fn list(&self, query: &str, fields: &str) -> Result<Vec<Value>> {
        let fields = format!("nextPageToken,incompleteSearch,files({fields})");
        list_pages(
            &self.api(),
            API,
            "files",
            &[
                ("q", query),
                ("fields", &fields),
                ("corpora", "drive"),
                ("driveId", &self.drive_id),
                ("includeItemsFromAllDrives", "true"),
                ("supportsAllDrives", "true"),
                ("pageSize", "100"),
            ],
        )
    }

    pub fn sources(&self) -> Result<Vec<Document>> {
        if let Ok(ids) = std::env::var("GRUN_COMPANY_DRIVE_SOURCE_IDS") {
            return ids
                .split(',')
                .map(str::trim)
                .map(|id| {
                    ensure!(valid_id(id), "ID sumber Drive tidak valid.");
                    let file = get(
                        &self.api(),
                        &format!("{API}/{id}"),
                        &[
                            ("supportsAllDrives", "true"),
                            ("fields", "id,name,mimeType,driveId,trashed"),
                        ],
                    )?
                    .json("memeriksa sumber yang dipilih")?;
                    ensure!(
                        file["driveId"] == self.drive_id && file["trashed"] == false,
                        "Sumber yang dipilih tidak aktif pada Shared Drive tujuan."
                    );
                    Ok(serde_json::from_value(file)?)
                })
                .collect();
        }
        let query = "trashed = false and (name contains 'Sales' or name contains 'Marketing' \
            or name contains 'sales' or name contains 'marketing')";
        self.list(query, "id,name,mimeType,appProperties")?
            .into_iter()
            .filter(|file| {
                file["mimeType"] != FOLDER_MIME && file["appProperties"]["grunReportKey"].is_null()
            })
            .map(|file| Ok(serde_json::from_value(file)?))
            .collect()
    }

    fn folder(&self) -> Result<String> {
        let query = format!(
            "trashed = false and '{}' in parents and mimeType = '{}' and name = 'AI Office'",
            self.drive_id, FOLDER_MIME
        );
        let folders = self.list(&query, "id,capabilities(canAddChildren)")?;
        ensure!(
            folders.len() == 1,
            "Folder AI Office yang sudah ada tidak memiliki satu kecocokan di root Shared Drive."
        );
        Ok(checked_id(&folders[0]["id"])?.to_owned())
    }

    pub fn open(&self, doc: &Document) -> Result<String> {
        ensure!(valid_id(&doc.id), "ID dokumen Drive tidak valid.");
        let path = format!("{API}/{}", doc.id);
        let api = self.api();
        let response = match doc.mime_type.as_str() {
            "application/vnd.google-apps.document" => get(
                &api,
                &format!("{path}/export"),
                &[("mimeType", "text/plain")],
            )?,
            "text/plain" | "text/markdown" | "text/csv" | "application/pdf" => get(
                &api,
                &path,
                &[("alt", "media"), ("supportsAllDrives", "true")],
            )?,
            _ => anyhow::bail!("Format sumber belum dapat dibaca: {}.", doc.mime_type),
        };
        let bytes =
            response.checked("membuka dokumen sumber (perlu izin baca dan ekspor/unduh)")?;
        ensure!(!bytes.is_empty(), "Dokumen sumber kosong.");
        let text = if doc.mime_type == "application/pdf" {
            pdf_text(&bytes)?
        } else {
            String::from_utf8(bytes).context("Dokumen sumber bukan teks UTF-8.")?
        };
        ensure!(!text.trim().is_empty(), "Dokumen sumber kosong.");
        Ok(text)
    }

    pub fn preflight(&self) -> Result<Value> {
        let folder = self.folder()?;
        let meta = get(
            &self.api(),
            &format!("{API}/{folder}"),
            &[
                ("supportsAllDrives", "true"),
                ("fields", "id,capabilities(canAddChildren)"),
            ],
        )?
        .json("memeriksa izin folder AI Office")?;
        ensure!(
            meta["capabilities"]["canAddChildren"] == true,
            "Folder AI Office memerlukan capabilities.canAddChildren untuk akun perusahaan (peran Contributor atau lebih tinggi)."
        );
        Ok(json!({ "account": self.account, "driveId": self.drive_id, "folderId": folder }))
    }

    pub fn read_published(&self, id: &str) -> Result<(String, String, String)> {
        ensure!(valid_id(id), "ID laporan tidak valid");
        let folder = self.folder()?;
        let path = format!("{API}/{id}");
        let item = get(
            &self.api(),
            &path,
            &[
                ("supportsAllDrives", "true"),
                (
                    "fields",
                    "id,name,driveId,mimeType,parents,webViewLink,appProperties,trashed",
                ),
            ],
        )?
        .json("membaca metadata laporan AI Office")?;
        ensure!(
            item["id"] == id
                && item["driveId"] == self.drive_id
                && item["mimeType"] == "text/plain"
                && item["trashed"] == false
                && item["parents"]
                    .as_array()
                    .is_some_and(|p| p.contains(&json!(folder)))
                && item["appProperties"]["grunReportKey"]
                    .as_str()
                    .is_some_and(|key| key.starts_with("grun-sales-marketing-v1-")),
            "Laporan tidak termasuk publikasi Sales & Marketing di folder AI Office"
        );
        let title = item["name"]
            .as_str()
            .context("Judul laporan tidak tersedia")?;
        let link = item["webViewLink"]
            .as_str()
            .context("Tautan laporan tidak tersedia")?;
        let bytes = get(
            &self.api(),
            &path,
            &[("supportsAllDrives", "true"), ("alt", "media")],
        )?
        .checked("membaca isi laporan AI Office")?;
        Ok((title.into(), link.into(), String::from_utf8(bytes)?))
    }

    pub fn publish(&self, key: &str, title: &str, text: &str) -> Result<Value> {
        let target = self.preflight()?;
        let folder = checked_id(&target["folderId"])?;
        ensure!(valid_id(key), "Kunci publikasi tidak valid.");
        let state_path = self.state_dir.join("company-publications.json");
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.state_dir.join("company-publications.lock"))?;
        FileExt::lock_exclusive(&lock)?;
        let mut state: serde_json::Map<String, Value> = match fs::read(&state_path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Default::default(),
            Err(error) => return Err(error.into()),
        };
        let state_key = format!("{folder}:{key}");
        let query = format!(
            "trashed = false and '{folder}' in parents and appProperties has {{ key='grunReportKey' and value='{key}' }}"
        );
        let matches = self.list(&query, "id,webViewLink")?;
        ensure!(
            matches.len() <= 1,
            "Drive sudah memiliki lebih dari satu laporan untuk permintaan ini."
        );
        let api = self.api();
        let id = if let Some(existing) = matches.first() {
            checked_id(&existing["id"])?.to_owned()
        } else if let Some(saved) = state.get(&state_key) {
            checked_id(saved)?.to_owned()
        } else {
            let id = api.reserve_id()?;
            state.insert(state_key, json!(id));
            let mut file = NamedTempFile::new_in(&self.state_dir)?;
            serde_json::to_writer(&mut file, &state)?;
            file.as_file().sync_all()?;
            file.persist(&state_path)?;
            fs::File::open(&self.state_dir)?.sync_all()?;
            id
        };
        let metadata_url = format!("{API}/{id}");
        let fields = "id,parents,webViewLink,trashed,appProperties";
        let lookup = || {
            get(
                &api,
                &metadata_url,
                &[("supportsAllDrives", "true"), ("fields", fields)],
            )
        };
        let existing = lookup()?;
        let outcome = if existing.status == 404 {
            let boundary = Uuid::new_v4();
            let metadata = json!({"id": id, "name": title, "parents": [folder], "mimeType": "text/plain",
                "appProperties": {"grunReportKey": key}});
            let body = format!(
                "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n\
                --{boundary}\r\nContent-Type: text/plain; charset=UTF-8\r\n\r\n{text}\r\n--{boundary}--\r\n"
            );
            let response = api.request(
                "POST",
                &format!("{UPLOAD}?uploadType=multipart&supportsAllDrives=true"),
                Some((
                    &format!("multipart/related; boundary={boundary}"),
                    body.as_bytes(),
                )),
            )?;
            let conflicted = response.status == 409;
            if !conflicted {
                response.checked("menulis laporan ke folder AI Office")?;
            }
            if conflicted { "existing" } else { "created" }
        } else {
            existing.checked("memeriksa laporan yang sudah dibuat")?;
            "existing"
        };
        let reopened = lookup()?.json("membuka kembali metadata laporan")?;
        let matching_parent = reopened["parents"]
            .as_array()
            .is_some_and(|ids| ids.contains(&json!(folder)));
        ensure!(
            matching_parent
                && reopened["appProperties"]["grunReportKey"] == key
                && reopened["trashed"] == false,
            "Laporan tersimpan tidak memiliki folder dan kunci publikasi yang diharapkan."
        );
        let bytes = get(
            &api,
            &metadata_url,
            &[("alt", "media"), ("supportsAllDrives", "true")],
        )?
        .checked("membuka kembali isi laporan")?;
        ensure!(
            outcome == "existing" || bytes == text.as_bytes(),
            "Isi laporan yang dibuka kembali berbeda."
        );
        ensure!(!bytes.is_empty(), "Isi laporan yang dibuka kembali kosong.");
        Ok(
            json!({ "status": outcome, "id": id, "webViewLink": reopened["webViewLink"], "verifiedBytes": bytes.len(), "matchesCurrentDraft": bytes == text.as_bytes() }),
        )
    }
}

fn pdf_text(bytes: &[u8]) -> Result<String> {
    const MAX_TEXT: u64 = 2 * 1024 * 1024;
    let mut file = NamedTempFile::new()?;
    file.write_all(bytes)?;
    let mut child = Command::new("pdftotext")
        .args(["-layout", "-enc", "UTF-8"])
        .arg(file.path())
        .arg("-")
        .env_remove("WINDSOR_API_KEY")
        .env_remove("GRUN_DRIVE_ACCESS_TOKEN")
        .env_remove("GRUN_GOOGLE_CLIENT_ID")
        .env_remove("GRUN_GOOGLE_CLIENT_SECRET")
        .env_remove("GRUN_GOOGLE_REFRESH_TOKEN")
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .context("Sumber PDF memerlukan pdftotext (poppler-utils).")?;
    let stdout = child.stdout.take().expect("stdout PDF dipasang");
    let mut text = Vec::new();
    let read = stdout.take(MAX_TEXT + 1).read_to_end(&mut text);
    if read.is_err() || text.len() > MAX_TEXT as usize {
        let _ = child.kill();
        let _ = child.wait();
        anyhow::bail!("Teks PDF tidak dapat dibaca dalam batas 2 MiB.");
    }
    ensure!(child.wait()?.success(), "Teks sumber PDF gagal diekstrak.");
    String::from_utf8(text).context("Teks hasil ekstraksi PDF bukan UTF-8.")
}

fn checked_id(value: &Value) -> Result<&str> {
    value
        .as_str()
        .filter(|id| valid_id(id))
        .context("Drive tidak mengembalikan ID yang valid.")
}

fn get(api: &Drive<'_>, path: &str, params: &[(&str, &str)]) -> Result<Response> {
    api.request("GET", Url::parse_with_params(path, params)?.as_str(), None)
}

fn list_pages(
    api: &Drive<'_>,
    url: &str,
    collection: &str,
    params: &[(&str, &str)],
) -> Result<Vec<Value>> {
    let mut entries = Vec::new();
    let mut token = String::new();
    for _ in 0..20 {
        let mut query = params.to_vec();
        if !token.is_empty() {
            query.push(("pageToken", &token));
        }
        let body = get(api, url, &query)?.json("mencari data pada Shared Drive")?;
        ensure!(
            body["incompleteSearch"] != true,
            "Drive menandai pencarian sebagai tidak lengkap."
        );
        if let Some(items) = body[collection].as_array() {
            entries.extend(items.iter().cloned());
        }
        let Some(next) = body["nextPageToken"]
            .as_str()
            .filter(|next| !next.is_empty())
        else {
            return Ok(entries);
        };
        token = next.into();
    }
    anyhow::bail!("Pencarian Shared Drive belum selesai setelah 20 halaman.")
}
