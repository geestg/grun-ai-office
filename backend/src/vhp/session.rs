//! Sesi per akun, dipakai ulang antarproses sampai waktu kedaluwarsa dari VHP. Bila VHP tidak menyebut waktunya, sesi
//! dipakai sampai server menolaknya: masa berlakunya tidak ditebak, dan tidak ada login ulang yang tidak perlu.
//! Disimpan di direktori konfigurasi privat dengan mode 0600, terpisah dari data yang ditarik.

use super::{Account, Login};
use crate::snapshots::write_json;
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
};

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Session {
    /// Server dan username pemilik sesi, sebagai sidik. Sesi milik akun lain tidak pernah dipakai.
    owner: u64,
    pub(super) token: String,
    pub(super) signed_in_at: DateTime<Utc>,
    /// Batas paling akhir. `None` bila VHP tidak mengirim waktu yang terbaca.
    pub(super) expires_at: Option<DateTime<Utc>>,
}

fn owner(login: &Login) -> u64 {
    let mut hasher = DefaultHasher::new();
    (login.base.as_str(), &login.username).hash(&mut hasher);
    hasher.finish()
}

fn name(account: Account) -> String {
    format!("vhp-session-{}.json", account.id())
}

pub(super) fn lock(folder: &Path, name: &str) -> Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).truncate(false).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(folder.join(name)).context("Kunci VHP tidak dapat dibuka.")?;
    FileExt::lock_exclusive(&file)?;
    Ok(file)
}

pub(super) struct Sessions {
    folder: PathBuf,
    account: Account,
}

impl Sessions {
    pub(super) fn new(folder: PathBuf, account: Account) -> Self {
        Self { folder, account }
    }

    pub(super) fn folder(&self) -> &Path {
        &self.folder
    }

    fn stored(&self, login: &Login, now: DateTime<Utc>) -> Option<Session> {
        let session: Session = serde_json::from_slice(&fs::read(self.folder.join(name(self.account))).ok()?).ok()?;
        let expired = session.expires_at.is_some_and(|end| end <= now);
        (session.owner == owner(login) && !expired).then_some(session)
    }

    /// Ada sesi tersimpan yang belum lewat waktunya. Server tetap dapat menolaknya.
    pub(super) fn ready(&self, login: &Login, now: DateTime<Utc>) -> bool {
        self.stored(login, now).is_some()
    }

    /// Token yang masih berlaku. `rejected` adalah token yang baru saja ditolak server, jadi tidak dipakai lagi.
    /// Kuncinya membuat dua proses tidak login bersamaan untuk akun yang sama.
    pub(super) fn token(
        &self,
        login: &Login,
        rejected: Option<&str>,
        now: DateTime<Utc>,
        sign_in: impl FnOnce() -> Result<(String, Option<DateTime<Utc>>)>,
    ) -> Result<String> {
        let _lock = lock(&self.folder, &format!("vhp-session-{}.lock", self.account.id()))?;
        if let Some(session) = self.stored(login, now).filter(|session| rejected != Some(session.token.as_str())) {
            return Ok(session.token);
        }
        let (token, expires_at) = sign_in()?;
        write_json(&self.folder, &name(self.account), &Session { owner: owner(login), token: token.clone(), signed_in_at: now, expires_at })?;
        Ok(token)
    }
}

/// Keadaan sesi untuk status, tanpa tokennya.
pub(super) fn describe(folder: &Path, account: Account, login: &Login, now: DateTime<Utc>) -> String {
    let wita = |time: DateTime<Utc>| time.with_timezone(&crate::sales_production::WITA).format("%d-%m-%Y %H:%M WITA");
    match Sessions::new(folder.into(), account).stored(login, now) {
        Some(session @ Session { expires_at: Some(end), .. }) => format!("dari login {}, dipakai sampai server menolaknya, paling lambat {}", wita(session.signed_in_at), wita(end)),
        Some(session) => format!("dari login {}, dipakai sampai server menolaknya", wita(session.signed_in_at)),
        None => "belum ada atau sudah habis".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeDelta;

    fn login(username: &str) -> Login {
        Login { base: "https://a.vhp-node1.com/X/rest/vhp".parse().unwrap(), username: username.into(), password: "p".into() }
    }

    #[test]
    fn a_session_is_reused_until_it_expires_and_never_crosses_accounts() {
        let folder = tempfile::tempdir().unwrap();
        let now = DateTime::parse_from_rfc3339("2026-12-31T02:00:00Z").unwrap().to_utc();
        let hour = TimeDelta::hours(1);
        let uluwatu = Sessions::new(folder.path().into(), Account::Uluwatu);
        let take = |sessions: &Sessions, who: &str, rejected: Option<&str>, at, fresh: &str| {
            sessions.token(&login(who), rejected, at, || Ok((fresh.to_owned(), Some(at + hour)))).unwrap()
        };
        assert_eq!(take(&uluwatu, "a", None, now, "satu"), "satu");
        assert_eq!(take(&uluwatu, "a", None, now + hour / 2, "dua"), "satu", "dipakai ulang");
        assert_eq!(take(&uluwatu, "a", None, now + hour, "dua"), "dua", "sudah habis");
        assert_eq!(take(&uluwatu, "a", Some("dua"), now + hour, "tiga"), "tiga", "ditolak server");
        assert_eq!(take(&uluwatu, "b", None, now + hour, "empat"), "empat", "username lain");
        assert_eq!(take(&Sessions::new(folder.path().into(), Account::Collective), "b", None, now + hour, "lima"), "lima");
        assert_eq!(take(&uluwatu, "b", None, now + hour, "x"), "empat");
        // Kedaluwarsa yang tidak terbaca: dipakai sampai server menolaknya, bukan sampai batas yang ditebak.
        assert_eq!(uluwatu.token(&login("b"), Some("empat"), now + hour, || Ok(("enam".into(), None))).unwrap(), "enam");
        assert_eq!(take(&uluwatu, "b", None, now + hour * 100, "x"), "enam");
        assert!(describe(folder.path(), Account::Uluwatu, &login("b"), now).contains("dipakai sampai server menolaknya"));
        assert_eq!(take(&uluwatu, "b", Some("enam"), now + hour * 100, "tujuh"), "tujuh");
        assert!(uluwatu.token(&login("b"), Some("tujuh"), now, || anyhow::bail!("ditolak")).is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let state = fs::metadata(folder.path().join("vhp-session-collective.json")).unwrap();
            assert_eq!(state.permissions().mode() & 0o777, 0o600);
        }
    }
}
