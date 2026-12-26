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

    pub(super) fn access_token(&self, force: bool) -> Result<String> {
        self.update(force, |refresh_token| {
            let mut endpoint = Url::parse(&self.base).context("URL Supabase RO tidak valid.")?;
            endpoint.set_path("/auth/v1/token");
            endpoint.set_query(Some("grant_type=refresh_token"));
            let body = serde_json::json!({ "refresh_token": refresh_token }).to_string();
            let received =
                supabase_request(&endpoint, Some((&self.key, None)), Some(&body), "8192")
                    .context("Refresh Supabase Auth gagal.")?;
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

        let parent = self
            .path
            .parent()
            .context("Lokasi profil Supabase RO tidak valid.")?;
        let mut file = NamedTempFile::new_in(parent)
            .context("Tidak dapat menyiapkan penyimpanan sesi Supabase RO.")?;
        let next = refresh(&current.refresh_token)?;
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
