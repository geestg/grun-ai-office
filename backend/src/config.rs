use crate::{consent::Consent, people::People, supabase_sales::SalesSource};
use anyhow::{Context, Result, bail, ensure};
use reqwest::Url;
use std::{collections::HashSet, env, path::PathBuf, sync::Arc};

pub struct Config {
    pub port: u16,
    pub access_code: String,
    /// Kode per orang. Kosong berarti kantor memakai satu PIN bersama.
    pub people: Option<People>,
    pub origins: HashSet<String>,
    pub public_url: String,
    pub luna_url: Url,
    pub luna_key: Option<String>,
    pub consent: Consent,
    pub max_tokens: u32,
    pub rate_limit: usize,
    pub daily_limit: usize,
    pub task_dir: PathBuf,
    /// Penyimpanan tugas kantor yang menerbitkan briefing terjadwal. Bila diisi, kantor ini hanya menyalinnya.
    pub(crate) official_briefings: Option<PathBuf>,
    pub(crate) sales_source: Option<Arc<SalesSource>>,
    pub(crate) google_hotels_snapshots: Option<PathBuf>,
    /// Catatan Daily Forecast VHP milik operator, berkas privat di luar repo.
    pub(crate) vhp_forecast: Option<PathBuf>,
    /// ID Google Sheets Sales CRM. Hanya diisi setelah pemilik CRM menyetujui pembacaannya.
    pub(crate) sales_crm: Option<String>,
}

impl Config {
    pub fn load() -> Result<Self> {
        dotenvy::dotenv().ok();
        let port = positive("PORT", 3001)?;
        let mut origins = HashSet::from([
            format!("http://127.0.0.1:{port}"),
            format!("http://localhost:{port}"),
            "http://127.0.0.1:5173".into(),
            "http://localhost:5173".into(),
        ]);
        if let Ok(value) = env::var("ALLOWED_ORIGINS") {
            origins.extend(
                value
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned),
            );
        }
        let public_url = setting("A2A_PUBLIC_URL", &format!("http://127.0.0.1:{port}"));
        let public = Url::parse(&public_url).context("A2A_PUBLIC_URL tidak valid")?;
        ensure!(
            matches!(public.scheme(), "http" | "https")
                && public.host().is_some()
                && public.username().is_empty()
                && public.password().is_none()
                && public.query().is_none()
                && public.fragment().is_none(),
            "A2A_PUBLIC_URL harus berupa URL HTTP(S) yang valid"
        );
        let luna_key = env::var("GRUN_RUST_OPENAI_API_KEY")
            .ok()
            .map(|key| key.trim().to_owned())
            .filter(|key| !key.is_empty());
        let mock = env::var("GRUN_RUST_OPENAI_MOCK_URL")
            .ok()
            .filter(|url| !url.is_empty());
        ensure!(
            luna_key.is_none() || mock.is_none(),
            "Gunakan kredensial Rust atau endpoint mock secara terpisah."
        );
        ensure!(
            mock.is_none() || crate::hermes::fixture_enabled(),
            "Endpoint mock hanya untuk tes dengan GRUN_HERMES_FIXTURE=1."
        );
        let luna_url = match mock {
            Some(url) => mock_url(&url)?,
            None => Url::parse(LUNA_ENDPOINT)?,
        };
        let access_code = env::var("ACCESS_CODE").unwrap_or_default();
        let task_dir = PathBuf::from(setting("TASK_DATA_DIR", "data/tasks"));
        let official_briefings = env::var_os("GRUN_BRIEFING_OFFICIAL_DIR").filter(|path| !path.is_empty()).map(PathBuf::from);
        let real = |path: &PathBuf| path.canonicalize().unwrap_or_else(|_| path.clone());
        ensure!(
            official_briefings.as_ref().is_none_or(|path| real(path) != real(&task_dir)),
            "GRUN_BRIEFING_OFFICIAL_DIR harus penyimpanan kantor lain, bukan TASK_DATA_DIR sendiri."
        );
        let people = env::var_os("GRUN_PEOPLE").filter(|path| !path.is_empty()).map(|path| People::load(path.as_ref(), &task_dir)).transpose()?;
        ensure!(people.is_none() || !access_code.is_empty(), "GRUN_PEOPLE memerlukan ACCESS_CODE.");
        Ok(Self {
            port,
            origins,
            public_url: public_url.trim_end_matches('/').into(),
            access_code,
            people,
            luna_url,
            luna_key,
            consent: Consent::parse(&setting("GRUN_LUNA_APPROVED_SOURCES", ""))?,
            max_tokens: positive("MAX_TOKENS", 1500)?,
            rate_limit: positive("RATE_PER_MINUTE", 15)?,
            daily_limit: positive("DAILY_MAX_REQUESTS", 300)?,
            task_dir,
            official_briefings,
            sales_source: SalesSource::from_env()?.map(Arc::new),
            google_hotels_snapshots: env::var_os("GRUN_GOOGLE_HOTELS_SNAPSHOTS")
                .filter(|path| !path.is_empty())
                .map(PathBuf::from),
            vhp_forecast: env::var_os("GRUN_VHP_FORECAST")
                .filter(|path| !path.is_empty())
                .map(PathBuf::from),
            sales_crm: Some(setting("GRUN_SALES_CRM_SHEET", "")).filter(|id| !id.is_empty()),
        })
    }
    pub fn luna_configured(&self) -> bool {
        self.luna_key.is_some() || self.luna_url.scheme() == "http"
    }
}

pub const LUNA_ENDPOINT: &str = "https://api.openai.com/v1/chat/completions";

fn setting(key: &str, default: &str) -> String {
    env::var(key)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| default.into())
}

fn positive<T>(name: &str, default: T) -> Result<T>
where
    T: ToString + std::str::FromStr + PartialEq + Default,
{
    match setting(name, &default.to_string()).parse::<T>() {
        Ok(value) if value != T::default() => Ok(value),
        _ => bail!("{name} harus bilangan bulat positif yang valid"),
    }
}

fn mock_url(input: &str) -> Result<Url> {
    let url = Url::parse(input).context("GRUN_RUST_OPENAI_MOCK_URL tidak valid")?;
    ensure!(
        url.scheme() == "http"
            && matches!(url.host_str(), Some("127.0.0.1" | "[::1]"))
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/v1/chat/completions"
            && url.query().is_none()
            && url.fragment().is_none(),
        "GRUN_RUST_OPENAI_MOCK_URL harus berupa HTTP loopback dengan path /v1/chat/completions"
    );
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mock_requires_a_loopback_chat_path() {
        assert!(mock_url("http://127.0.0.1:3002/v1/chat/completions").is_ok());
        assert!(mock_url("https://api.example.com/v1/chat/completions").is_err());
        assert!(mock_url("http://127.0.0.1:3002/v1/chat/completions?forward=x").is_err());
    }
}
