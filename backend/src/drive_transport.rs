use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{
    io::Write,
    process::{Command, Stdio},
};
use tempfile::NamedTempFile;

pub const API: &str = "https://www.googleapis.com/drive/v3/files";
pub const UPLOAD: &str = "https://www.googleapis.com/upload/drive/v3/files";
pub const TOKEN_ENV: &str = "GRUN_DRIVE_ACCESS_TOKEN";
pub const FOLDER_MIME: &str = "application/vnd.google-apps.folder";
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Response {
    pub fn checked(self, action: &str) -> Result<Vec<u8>> {
        match self.status {
            200..=299 => Ok(self.body),
            401 => {
                bail!("Token Google tidak berlaku atau sudah kedaluwarsa. Ambil access token baru.")
            }
            403 => bail!("Drive HTTP 403 saat {action}. Periksa izin akun dan cakupan OAuth."),
            429 => bail!("Drive membatasi permintaan. Tunggu sebentar sebelum mengulangi."),
            status => bail!("Drive HTTP {status} saat {action}."),
        }
    }

    pub fn json(self, action: &str) -> Result<Value> {
        serde_json::from_slice(&self.checked(action)?)
            .context("Respons Drive bukan JSON yang valid.")
    }
}

pub struct Drive<'a> {
    pub token: &'a str,
}

impl Drive<'_> {
    pub fn request(
        &self,
        method: &str,
        url: &str,
        body: Option<(&str, &[u8])>,
    ) -> Result<Response> {
        Self::request_with_token(method, url, body, Some(self.token))
    }

    pub fn request_with_token(
        method: &str,
        url: &str,
        body: Option<(&str, &[u8])>,
        token: Option<&str>,
    ) -> Result<Response> {
        let send = || Self::send(method, url, body, token, false);
        // Hanya pembacaan yang diulang. Unggahan yang terputus bisa saja sudah diterima Google.
        if method == "GET" && body.is_none() { crate::retry::read(|found: &Response| found.status, send) } else { send() }
    }

    /// Unduhan yang dialihkan Google ke host lain. curl tidak meneruskan token ke host itu.
    pub fn download(&self, url: &str) -> Result<Response> {
        crate::retry::read(|found: &Response| found.status, || Self::send("GET", url, None, Some(self.token), true))
    }

    fn send(
        method: &str,
        url: &str,
        body: Option<(&str, &[u8])>,
        token: Option<&str>,
        follow: bool,
    ) -> Result<Response> {
        let mut command = Command::new("curl");
        if follow {
            command.args(["--disable", "--location", "--max-redirs", "2", "--proto-redir", "=https"]);
        }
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

    pub fn reserve_id(&self) -> Result<String> {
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

    pub fn create_or_get(&self, url: &str, id: &str, body: (&str, &[u8])) -> Result<Value> {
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

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn parse_response(mut raw: Vec<u8>) -> Result<Response> {
    let split = raw
        .iter()
        .rposition(|b| *b == b'\n')
        .context("Kode HTTP Drive tidak tersedia.")?;
    let status = std::str::from_utf8(&raw[split + 1..])?.parse::<u16>()?;
    raw.truncate(split);
    Ok(Response { status, body: raw })
}
