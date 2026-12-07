//! Unggah laporan pilot ke My Drive melalui Drive API v3.
//! cargo run --locked --manifest-path backend/Cargo.toml --example pilot_drive -- data/grun-pilot.html
//! Sediakan access token OAuth akun uji dengan scope drive.file melalui
//! GRUN_DRIVE_ACCESS_TOKEN. Gunakan variabel sementara dari terminal.

use anyhow::{Context, Result, bail, ensure};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    env,
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
};
use tempfile::NamedTempFile;

pub(crate) const API: &str = "https://www.googleapis.com/drive/v3/files";
pub(crate) const UPLOAD: &str = "https://www.googleapis.com/upload/drive/v3/files";
pub(crate) const TOKEN_ENV: &str = "GRUN_DRIVE_ACCESS_TOKEN";
const FOLDER_NAME: &str = "GRÜN AI Office Pilot";
pub(crate) const FOLDER_MIME: &str = "application/vnd.google-apps.folder";
pub(crate) const MAX_HTML_BYTES: usize = 256 * 1024;

#[derive(Default, Deserialize, Serialize)]
struct State {
    folder_id: Option<String>,
    reports: BTreeMap<String, String>,
}

pub(crate) struct Response {
    pub(crate) status: u16,
    pub(crate) body: Vec<u8>,
}

impl Response {
    pub(crate) fn checked(self, action: &str) -> Result<Vec<u8>> {
        match self.status {
            200..=299 => Ok(self.body),
            401 => {
                bail!("Token Google tidak berlaku atau sudah kedaluwarsa. Ambil access token baru.")
            }
            403 => bail!("Drive menolak {action}. Periksa akun uji dan scope drive.file."),
            429 => bail!("Drive membatasi permintaan. Tunggu sebentar sebelum mengulangi."),
            status => bail!("Drive HTTP {status} saat {action}."),
        }
    }

    pub(crate) fn json(self, action: &str) -> Result<Value> {
        serde_json::from_slice(&self.checked(action)?)
            .context("Respons Drive bukan JSON yang valid.")
    }
}

pub(crate) struct Drive<'a> {
    pub(crate) token: &'a str,
}

impl Drive<'_> {
    pub(crate) fn request(
        &self,
        method: &str,
        url: &str,
        body: Option<(&str, &[u8])>,
    ) -> Result<Response> {
        Self::request_with_token(method, url, body, Some(self.token))
    }

    pub(crate) fn request_with_token(
        method: &str,
        url: &str,
        body: Option<(&str, &[u8])>,
        token: Option<&str>,
    ) -> Result<Response> {
        let mut command = Command::new("curl");
        command
            .args([
                "--disable",
                "--silent",
                "--max-time",
                "45",
                "--max-filesize",
                "2097152",
                "--proto",
                "=https",
                "--request",
                method,
                "--write-out",
                "\n%{http_code}",
                "--config",
                "-",
            ])
            .env_remove(TOKEN_ENV)
            .env_remove("WINDSOR_API_KEY")
            .env_remove("GRUN_GOOGLE_CLIENT_ID")
            .env_remove("GRUN_GOOGLE_CLIENT_SECRET")
            .env_remove("GRUN_GOOGLE_REFRESH_TOKEN")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        // Tempfile membatasi akses ke isi laporan selama proses unggah.
        let mut temporary = None;
        if let Some((content_type, content)) = body {
            let mut file = NamedTempFile::new()?;
            file.write_all(content)?;
            command
                .arg("--header")
                .arg(format!("Content-Type: {content_type}"));
            command
                .arg("--data-binary")
                .arg(format!("@{}", file.path().display()));
            temporary = Some(file);
        }

        // Token lewat stdin curl agar tidak muncul pada argumen proses.
        let mut child = command
            .spawn()
            .context("curl diperlukan untuk mengakses Google Drive.")?;
        let sent = (|| -> Result<()> {
            let mut stdin = child.stdin.take().context("Stdin curl tidak tersedia.")?;
            writeln!(stdin, "url = \"{url}\"")?;
            if let Some(token) = token {
                writeln!(stdin, "header = \"Authorization: Bearer {token}\"")?;
            }
            Ok(())
        })();
        let output = child
            .wait_with_output()
            .context("Gagal menunggu respons Drive.")?;
        drop(temporary);
        sent.context("Gagal meneruskan permintaan ke curl.")?;
        ensure!(
            output.status.success(),
            "Permintaan Drive gagal di jaringan atau melewati batas uji."
        );
        parse_response(output.stdout)
    }

    pub(crate) fn reserve_id(&self) -> Result<String> {
        let response = self
            .request(
                "GET",
                &format!("{API}/generateIds?count=1&space=drive"),
                None,
            )?
            .json("memesan ID Drive")?;
        let id = response["ids"][0]
            .as_str()
            .context("Drive tidak memberi ID file.")?;
        ensure!(valid_id(id), "ID yang dikembalikan Drive tidak valid.");
        Ok(id.to_owned())
    }

    pub(crate) fn create_or_get(&self, url: &str, id: &str, body: (&str, &[u8])) -> Result<Value> {
        const FIELDS: &str = "id,name,mimeType,parents,webViewLink,trashed";
        ensure!(valid_id(id), "ID pada status lokal pilot tidak valid.");
        let separator = if url.contains('?') { '&' } else { '?' };
        let response = self.request(
            "POST",
            &format!("{url}{separator}fields={FIELDS}"),
            Some(body),
        )?;
        if response.status == 409 {
            // ID disimpan sebelum POST. Konflik setelah retry berarti ID itu sudah dipakai.
            self.request("GET", &format!("{API}/{id}?fields={FIELDS}"), None)?
                .json("memeriksa file yang sudah dibuat")
        } else {
            response.json("membuat file")
        }
    }
}

pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn parse_response(mut raw: Vec<u8>) -> Result<Response> {
    let split = raw
        .iter()
        .rposition(|b| *b == b'\n')
        .context("Kode HTTP Drive tidak tersedia.")?;
    let status = std::str::from_utf8(&raw[split + 1..])?.parse::<u16>()?;
    raw.truncate(split);
    Ok(Response { status, body: raw })
}

fn digest(html: &[u8]) -> Result<String> {
    let mut child = Command::new("sha256sum")
        .env_remove(TOKEN_ENV)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .context("sha256sum diperlukan untuk memeriksa duplikasi laporan.")?;
    let sent = child
        .stdin
        .take()
        .context("Stdin sha256sum tidak tersedia.")?
        .write_all(html);
    let output = child.wait_with_output()?;
    sent?;
    ensure!(output.status.success(), "Gagal menghitung hash laporan.");
    let output = std::str::from_utf8(&output.stdout)?;
    let hash = output
        .split_whitespace()
        .next()
        .context("Hash laporan kosong.")?;
    ensure!(
        hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
        "Hash laporan tidak valid."
    );
    Ok(hash.to_owned())
}

pub(crate) fn save_state(path: &Path, state: &impl Serialize) -> Result<()> {
    let mut temporary =
        NamedTempFile::new_in(path.parent().context("Folder status tidak tersedia.")?)?;
    serde_json::to_writer(&mut temporary, state)?;
    temporary.as_file_mut().sync_all()?;
    temporary
        .persist(path)
        .context("Gagal menyimpan status unggahan.")?;
    Ok(())
}

fn upload(drive: &Drive<'_>, name: &str, html: &[u8], directory: &Path) -> Result<Value> {
    let hash = digest(html)?;
    fs::create_dir_all(directory)?;
    let lock = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(directory.join("pilot-drive.lock"))?;
    FileExt::lock_exclusive(&lock).context("Gagal mengunci status unggahan.")?;
    let path = directory.join("pilot-drive-state.json");
    let mut state: State = match fs::read(&path) {
        Ok(content) => {
            serde_json::from_slice(&content).context("Status unggahan lama tidak valid.")?
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => State::default(),
        Err(error) => return Err(error.into()),
    };

    let folder_id = match state.folder_id.clone() {
        Some(id) => id,
        None => {
            let id = drive.reserve_id()?;
            state.folder_id = Some(id.clone());
            save_state(&path, &state)?;
            id
        }
    };
    let folder_request = serde_json::to_vec(&json!({
        "id":folder_id, "name":FOLDER_NAME, "mimeType":FOLDER_MIME,
    }))?;
    let folder = drive.create_or_get(API, &folder_id, ("application/json", &folder_request))?;
    ensure!(
        folder["id"].as_str() == Some(&folder_id)
            && folder["mimeType"].as_str() == Some(FOLDER_MIME)
            && folder["trashed"] == false,
        "Folder Drive pilot tidak tersedia."
    );

    let id = match state.reports.get(&hash) {
        Some(id) => id.clone(),
        None => {
            let id = drive.reserve_id()?;
            state.reports.insert(hash, id.clone());
            save_state(&path, &state)?;
            id
        }
    };
    let boundary = format!("grun-pilot-{}", uuid::Uuid::new_v4().simple());
    let metadata = serde_json::to_string(&json!({
        "id":id, "name":name, "mimeType":"text/html", "parents":[folder_id],
    }))?;
    let mut multipart = format!(
        "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{metadata}\r\n\
         --{boundary}\r\nContent-Type: text/html; charset=UTF-8\r\n\r\n"
    )
    .into_bytes();
    multipart.extend_from_slice(html);
    multipart.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    let file = drive.create_or_get(
        &format!("{UPLOAD}?uploadType=multipart"),
        &id,
        (
            &format!("multipart/related; boundary={boundary}"),
            &multipart,
        ),
    )?;
    ensure!(
        file["id"].as_str() == Some(&id)
            && file["mimeType"].as_str() == Some("text/html")
            && file["parents"]
                .as_array()
                .is_some_and(|parents| parents.iter().any(|p| p.as_str() == Some(&folder_id)))
            && file["trashed"] == false,
        "File Drive tidak tersedia di folder pilot."
    );

    let downloaded = drive
        .request("GET", &format!("{API}/{id}?alt=media"), None)?
        .checked("memeriksa isi laporan")?;
    ensure!(downloaded == html, "Isi Drive berbeda dari laporan lokal.");
    Ok(json!({
        "status":"verified",
        "folder":FOLDER_NAME,
        "file_id":id,
        "web_view_link":file["webViewLink"].as_str().map(str::to_owned)
            .unwrap_or_else(|| format!("https://drive.google.com/open?id={id}")),
        "verified_bytes":html.len()
    }))
}

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [file] = args.as_slice() else {
        bail!("Berikan path laporan HTML, misalnya data/grun-pilot.html.");
    };
    let path = Path::new(file);
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .context("Nama laporan tidak valid.")?;
    ensure!(
        path.extension().is_some_and(|ext| ext == "html"),
        "Pilih file laporan .html."
    );
    let mut html = Vec::new();
    fs::File::open(path)
        .context("Laporan HTML belum tersedia.")?
        .take(MAX_HTML_BYTES as u64 + 1)
        .read_to_end(&mut html)?;
    ensure!(
        html.len() <= MAX_HTML_BYTES && html.starts_with(b"<!doctype html>"),
        "Pilih laporan HTML dari pilot_report dengan ukuran maksimal 256 KB."
    );
    let token = env::var(TOKEN_ENV)
        .context("Siapkan access token Google melalui GRUN_DRIVE_ACCESS_TOKEN.")?;
    ensure!(
        !token.is_empty()
            && token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~+/=".contains(&b)),
        "Format access token Google tidak valid."
    );
    let result = upload(&Drive { token: &token }, name, &html, Path::new("data"))?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_errors_do_not_print_response_content() {
        let response = parse_response(b"{\"secret\":\"private\"}\n401".to_vec()).unwrap();
        let error = response.checked("mengunggah").unwrap_err().to_string();
        assert!(error.contains("kedaluwarsa"));
        assert!(!error.contains("private"));
    }

    #[test]
    fn response_footer_preserves_exact_report_bytes() {
        let response = parse_response(b"<html>\nlaporan\n\n200".to_vec()).unwrap();
        assert_eq!(response.checked("memeriksa").unwrap(), b"<html>\nlaporan\n");
        assert!(!valid_id("file?alt=media"));
    }
}
