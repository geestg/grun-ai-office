use super::{PILOT_READER_ROLE, PILOT_VIEW, safe_header, supabase_request, token_claims};
use anyhow::{Context, Result, ensure};
use chrono::Utc;
use fs2::FileExt;
use reqwest::Url;
use serde::Deserialize;
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

const EARLY_REFRESH_SECONDS: i64 = 60;

/// Supabase menolak sesi ini. Mengulang tidak menolong; yang memulihkannya hanya login baru.
#[derive(Debug)]
pub(super) struct Refused(pub(super) String);

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Supabase menolak sesi pembaca ({}). Login ulang dengan scripts/supabase-ro-login.py.", self.0)
    }
}

impl std::error::Error for Refused {}

/// Penolakan terakhir, disimpan di samping profil. Isinya ID sesi dan kode, tanpa token.
#[derive(Deserialize, serde::Serialize)]
struct Refusal {
    sesi: String,
    exp: i64,
    kode: String,
}

/// 4xx dari endpoint token berarti sesinya ditolak, kecuali 408 dan 429. Selain itu gangguan sementara.
pub(super) fn outcome(status: u16, body: &[u8]) -> Result<()> {
    match status {
        200..=299 => Ok(()),
        400..=499 if !matches!(status, 408 | 429) => {
            let found: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
            let code = ["error_code", "error"].iter().filter_map(|key| found[*key].as_str())
                .find(|code| (1..=40).contains(&code.len()) && code.bytes().all(|byte| byte.is_ascii_lowercase() || byte == b'_'));
            Err(Refused(code.map_or_else(|| format!("HTTP {status}"), str::to_owned)).into())
        }
        _ => anyhow::bail!("Supabase Auth menjawab HTTP {status}."),
    }
}

pub(super) struct Profile {
    path: PathBuf,
    pub(super) base: String,
    pub(super) key: String,
}

#[derive(Deserialize)]
struct Session {
    access_token: String,
    refresh_token: String,
}

impl Profile {
    pub(super) fn open(path: PathBuf) -> Result<Self> {
        ensure!(
            path.is_absolute(),
            "Gunakan jalur absolut profil Supabase RO."
        );
        let parent = path
            .parent()
            .context("Lokasi profil Supabase RO tidak valid.")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            ensure!(
                parent.metadata()?.permissions().mode() & 0o077 == 0,
                "Direktori profil Supabase RO harus privat."
            );
        }
        let (base, key, _) = Self::load(&path)?;
        Ok(Self { path, base, key })
    }

    fn load(path: &Path) -> Result<(String, String, Session)> {
        let metadata = path
            .symlink_metadata()
            .context("Profil Supabase RO tidak dapat dibuka.")?;
        ensure!(
            metadata.is_file(),
            "Profil Supabase RO harus berupa berkas biasa."
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            ensure!(
                metadata.permissions().mode() & 0o777 == 0o600,
                "Profil Supabase RO harus bermode 0600."
            );
        }
        let values = dotenvy::from_path_iter(path)
            .and_then(|iter| iter.collect::<dotenvy::Result<HashMap<_, _>>>())
            .map_err(|_| anyhow::anyhow!("Format profil Supabase RO tidak valid."))?;
        let setting = |name: &str| {
            values
                .get(name)
                .filter(|value| !value.is_empty())
                .cloned()
                .with_context(|| format!("Profil Supabase RO memerlukan {name}."))
        };
        let base = setting("GRUN_SUPABASE_RO_URL")?;
        let key = setting("GRUN_SUPABASE_RO_PUBLISHABLE_KEY")?;
        ensure!(
            setting("GRUN_SUPABASE_RO_VIEW")? == PILOT_VIEW
                && key.starts_with("sb_publishable_")
                && safe_header(&key),
            "Profil kelola sesi Supabase RO harus memakai view dan publishable key pilot."
        );
        let session = Session {
            access_token: setting("GRUN_SUPABASE_RO_ACCESS_TOKEN")?,
            refresh_token: setting("GRUN_SUPABASE_RO_REFRESH_TOKEN")?,
        };
        session.validate(&base)?;
        Ok((base, key, session))
    }

    fn refusal_path(&self) -> PathBuf {
        self.path.with_extension("env.ditolak")
    }

    /// Kode penolakan yang masih berlaku untuk sesi di profil. Login baru mengganti sesinya, jadi otomatis gugur.
    pub(super) fn refused(&self) -> Option<String> {
        let (base, _, session) = Self::load(&self.path).ok()?;
        self.refused_for(&session.validate(&base).ok()?)
    }

    fn refused_for(&self, claims: &Claims) -> Option<String> {
        let found: Refusal = serde_json::from_slice(&std::fs::read(self.refusal_path()).ok()?).ok()?;
        (found.sesi == claims.session_id && found.exp == claims.exp).then_some(found.kode)
    }

    fn remember(&self, claims: &Claims, code: &str) -> Result<()> {
        let parent = self.path.parent().context("Lokasi profil Supabase RO tidak valid.")?;
        let mut file = NamedTempFile::new_in(parent)?;
        serde_json::to_writer(&mut file, &Refusal { sesi: claims.session_id.clone(), exp: claims.exp, kode: code.into() })?;
        file.persist(self.refusal_path()).map_err(|error| error.error)?;
        Ok(())
    }

    pub(super) fn access_token(&self, force: bool) -> Result<String> {
        self.update(force, |refresh_token| {
            let mut endpoint = Url::parse(&self.base).context("URL Supabase RO tidak valid.")?;
            endpoint.set_path("/auth/v1/token");
            endpoint.set_query(Some("grant_type=refresh_token"));
            let body = serde_json::json!({ "refresh_token": refresh_token }).to_string();
            let received =
                supabase_request(&endpoint, Some((&self.key, None)), Some(&body), "8192")
                    .context("Sesi Supabase tidak dapat diperbarui.")?;
            serde_json::from_slice(&received)
                .map_err(|_| anyhow::anyhow!("Respons refresh Supabase Auth tidak valid."))
        })
    }

    fn update(&self, force: bool, refresh: impl FnOnce(&str) -> Result<Session>) -> Result<String> {
        let mut options = OpenOptions::new();
        options.create(true).truncate(false).read(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let lock = options
            .open(self.path.with_extension("env.lock"))
            .context("Kunci sesi Supabase RO tidak dapat dibuka.")?;
        FileExt::lock_exclusive(&lock).context("Kunci sesi Supabase RO gagal diambil.")?;
        let (base, key, current) = Self::load(&self.path)?;
        ensure!(
            base == self.base && key == self.key,
            "Proyek profil Supabase RO berubah."
        );
        let old_claims = current.validate(&base)?;
        if !force && old_claims.exp > Utc::now().timestamp() + EARLY_REFRESH_SECONDS {
            return Ok(current.access_token);
        }
        // Perintah manual boleh mencoba lagi; pembacaan biasa tidak mengulang sesi yang sudah ditolak.
        if let Some(code) = self.refused_for(&old_claims).filter(|_| !force) {
            return Err(Refused(code).into());
        }

        let parent = self
            .path
            .parent()
            .context("Lokasi profil Supabase RO tidak valid.")?;
        let mut file = NamedTempFile::new_in(parent)
            .context("Tidak dapat menyiapkan penyimpanan sesi Supabase RO.")?;
        let next = refresh(&current.refresh_token).inspect_err(|error| {
            if let Some(Refused(code)) = error.downcast_ref() {
                let _ = self.remember(&old_claims, code).inspect_err(|error| eprintln!("Penolakan sesi tidak tercatat: {error:#}"));
            }
        })?;
        let new_claims = next.validate(&base)?;
        ensure!(
            new_claims.sub == old_claims.sub
                && new_claims.session_id == old_claims.session_id
                && new_claims.exp > Utc::now().timestamp() + EARLY_REFRESH_SECONDS,
            "Refresh Supabase Auth tidak mengembalikan sesi akun pilot yang sama dan aktif."
        );
        writeln!(file, "GRUN_SUPABASE_RO_URL={base}")?;
        writeln!(file, "GRUN_SUPABASE_RO_VIEW={PILOT_VIEW}")?;
        writeln!(file, "GRUN_SUPABASE_RO_PUBLISHABLE_KEY={key}")?;
        writeln!(file, "GRUN_SUPABASE_RO_ACCESS_TOKEN={}", next.access_token)?;
        writeln!(
            file,
            "GRUN_SUPABASE_RO_REFRESH_TOKEN={}",
            next.refresh_token
        )?;
        file.as_file()
            .sync_all()
            .context("Sinkronisasi profil Supabase RO gagal.")?;
        file.persist(&self.path)
            .map_err(|error| error.error)
            .context("Profil sesi Supabase RO tidak dapat diganti.")?;
        #[cfg(unix)]
        File::open(parent)?.sync_all()?;
        let _ = std::fs::remove_file(self.refusal_path());
        Ok(next.access_token)
    }
}

#[derive(Deserialize)]
struct Claims {
    sub: String,
    session_id: String,
    iss: String,
    role: String,
    exp: i64,
}

impl Session {
    fn validate(&self, base: &str) -> Result<Claims> {
        let claims: Claims = token_claims(&self.access_token)
            .and_then(|claims| serde_json::from_value(claims).ok())
            .context("Klaim access token sesi Supabase RO tidak lengkap.")?;
        ensure!(
            claims.role == PILOT_READER_ROLE
                && claims.iss == format!("{}/auth/v1", base.trim_end_matches('/'))
                && !claims.sub.is_empty()
                && !claims.session_id.is_empty()
                && safe_header(&self.refresh_token),
            "Sesi Supabase RO tidak cocok dengan proyek dan akun pembaca pilot."
        );
        Ok(claims)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use std::sync::{
        Barrier,
        atomic::{AtomicUsize, Ordering},
    };

    const BASE: &str = "https://example.supabase.co";

    fn token(exp: i64, role: &str) -> String {
        let claims = serde_json::json!({
            "sub": "test-reader", "session_id": "test-session",
            "iss": format!("{BASE}/auth/v1"), "role": role, "exp": exp,
        });
        format!(
            "header.{}.signature",
            URL_SAFE_NO_PAD.encode(claims.to_string())
        )
    }

    fn profile(dir: &tempfile::TempDir, access: &str, refresh: &str) -> Profile {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let path = dir.path().join("supabase-ro.env");
        let mut file = NamedTempFile::new_in(dir.path()).unwrap();
        writeln!(file, "GRUN_SUPABASE_RO_URL={BASE}\nGRUN_SUPABASE_RO_VIEW={PILOT_VIEW}\nGRUN_SUPABASE_RO_PUBLISHABLE_KEY=sb_publishable_test").unwrap();
        writeln!(file, "GRUN_SUPABASE_RO_ACCESS_TOKEN={access}\nGRUN_SUPABASE_RO_REFRESH_TOKEN={refresh}").unwrap();
        file.persist(&path).unwrap();
        Profile::open(path).unwrap()
    }

    #[test]
    fn only_a_client_error_counts_as_a_refusal() {
        let code = |status, body: &str| outcome(status, body.as_bytes()).unwrap_err().downcast::<Refused>().ok().map(|found| found.0);
        assert!(outcome(200, b"{}").is_ok());
        assert_eq!(code(400, r#"{"code":400,"error_code":"refresh_token_not_found","msg":"x"}"#).as_deref(), Some("refresh_token_not_found"));
        assert_eq!(code(400, r#"{"error":"invalid_grant"}"#).as_deref(), Some("invalid_grant"));
        // Isi yang tidak dikenal tidak ikut ke log.
        assert_eq!(code(401, r#"{"error_code":"Bearer eyJ0.rahasia"}"#).as_deref(), Some("HTTP 401"));
        for transient in [408, 429, 500, 503, 0] {
            assert_eq!(code(transient, r#"{"error_code":"over_request_rate_limit"}"#), None, "{transient}");
        }
    }

    #[test]
    fn a_refused_session_waits_for_a_new_login() {
        let dir = tempfile::tempdir().unwrap();
        let soon = Utc::now().timestamp();
        let old = profile(&dir, &token(soon - 5, PILOT_READER_ROLE), "lama");
        // Gangguan sementara tidak dicatat, jadi percobaan berikutnya tetap bertanya ke Supabase.
        for _ in 0..2 {
            assert!(old.update(false, |_| anyhow::bail!("putus")).is_err());
        }
        assert_eq!(old.refused(), None);
        assert!(old.update(false, |_| Err(Refused("refresh_token_not_found".into()).into())).is_err());
        assert_eq!(old.refused().as_deref(), Some("refresh_token_not_found"));
        let again = old.update(false, |_| panic!("sesi yang ditolak tidak dicoba lagi")).unwrap_err();
        assert!(again.downcast_ref::<Refused>().is_some());
        let noted = std::fs::read_to_string(old.refusal_path()).unwrap();
        assert!(!noted.contains("lama"), "token tidak ikut tersimpan");
        // Login menulis sesi baru, dan catatan lama gugur tanpa dibersihkan.
        let fresh = profile(&dir, &token(soon + 30, PILOT_READER_ROLE), "baru");
        assert_eq!(fresh.refused(), None);
        let next = token(soon + 3600, PILOT_READER_ROLE);
        assert_eq!(fresh.update(false, |_| Ok(Session { access_token: next.clone(), refresh_token: "berikutnya".into() })).unwrap(), next);
        assert!(!fresh.refusal_path().exists());
    }

    #[test]
    fn concurrent_requests_rotate_once_and_reload_the_private_pair() {
        let dir = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let path = dir.path().join("supabase-ro.env");
        let expired = token(Utc::now().timestamp() - 5, PILOT_READER_ROLE);
        let current = token(Utc::now().timestamp() + 3600, PILOT_READER_ROLE);
        let mut file = NamedTempFile::new_in(dir.path()).unwrap();
        writeln!(file, "GRUN_SUPABASE_RO_URL={BASE}").unwrap();
        writeln!(file, "GRUN_SUPABASE_RO_VIEW={PILOT_VIEW}").unwrap();
        writeln!(file, "GRUN_SUPABASE_RO_PUBLISHABLE_KEY=sb_publishable_test").unwrap();
        writeln!(file, "GRUN_SUPABASE_RO_ACCESS_TOKEN={expired}").unwrap();
        writeln!(file, "GRUN_SUPABASE_RO_REFRESH_TOKEN=old").unwrap();
        file.persist(&path).unwrap();
        let profiles = [
            Profile::open(path.clone()).unwrap(),
            Profile::open(path.clone()).unwrap(),
        ];
        let barrier = Barrier::new(profiles.len());
        let count = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for profile in &profiles {
                scope.spawn(|| {
                    barrier.wait();
                    let access = profile
                        .update(false, |refresh| {
                            assert_eq!(refresh, "old");
                            count.fetch_add(1, Ordering::Relaxed);
                            Ok(Session {
                                access_token: current.clone(),
                                refresh_token: "new".into(),
                            })
                        })
                        .unwrap();
                    assert_eq!(access, current);
                });
            }
        });
        assert_eq!(count.load(Ordering::Relaxed), 1);
        let (_, _, stored) = Profile::load(&path).unwrap();
        assert_eq!(stored.access_token, current);
        assert_eq!(stored.refresh_token, "new");

        assert!(
            profiles[0]
                .update(true, |_| Ok(Session {
                    access_token: token(Utc::now().timestamp() + 3600, "service_role"),
                    refresh_token: "untrusted".into(),
                }))
                .is_err()
        );
        let (_, _, stored) = Profile::load(&path).unwrap();
        assert_eq!(stored.refresh_token, "new");

        let mut source = super::super::SalesSource::new(
            BASE,
            PILOT_VIEW,
            Some(super::super::Credentials::Managed(
                Profile::open(path).unwrap(),
            )),
        )
        .unwrap();
        assert!(source.configure_v3("sales_production_v3_ro").is_err());
        assert!(source.configure_v3(super::super::PICK_UP_VIEW).is_ok());
    }
}
