use crate::supabase_sales::SalesSource;
use anyhow::{Context, Result, bail, ensure};
use reqwest::Url;
use std::{collections::HashSet, env, path::PathBuf, sync::Arc};

pub struct Config {
    pub port: u16,
    pub access_code: String,
    pub origins: HashSet<String>,
    pub public_url: String,
    pub luna_url: Url,
    pub luna_key: Option<String>,
    pub model: String,
    /// Model berjalan di laptop ini. Hanya model lokal yang boleh menerima data sumber perusahaan.
    pub local_model: bool,
    pub max_tokens: u32,
    pub rate_limit: usize,
    pub daily_limit: usize,
    pub task_dir: PathBuf,
    pub(crate) sales_source: Option<Arc<SalesSource>>,
    pub(crate) google_hotels_snapshots: Option<PathBuf>,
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
        let local = match (
            env::var("GRUN_RUST_LOCAL_MODEL_URL").ok().filter(|url| !url.is_empty()),
            env::var("GRUN_RUST_LOCAL_MODEL").ok().filter(|name| !name.trim().is_empty()),
        ) {
            (Some(url), Some(name)) => {
                ensure!(
                    luna_key.is_none() && mock.is_none(),
                    "Pilih model lokal, kredensial Rust, atau endpoint mock."
                );
                Some((loopback_url("GRUN_RUST_LOCAL_MODEL_URL", &url)?, name.trim().to_owned()))
            }
            (None, None) => None,
            _ => bail!("Isi GRUN_RUST_LOCAL_MODEL_URL dan GRUN_RUST_LOCAL_MODEL bersamaan."),
        };
        let local_model = local.is_some();
        let (luna_url, model) = match (local, mock) {
            (Some(local), _) => local,
            (None, Some(url)) => (
                loopback_url("GRUN_RUST_OPENAI_MOCK_URL", &url)?,
                crate::luna::MODEL.into(),
            ),
            (None, None) => (Url::parse(LUNA_ENDPOINT)?, crate::luna::MODEL.into()),
        };
        let access_code = env::var("ACCESS_CODE").unwrap_or_default();
        Ok(Self {
            port,
            origins,
            public_url: public_url.trim_end_matches('/').into(),
            access_code,
            luna_url,
            luna_key,
            model,
            local_model,
            max_tokens: positive("MAX_TOKENS", 1500)?,
            rate_limit: positive("RATE_PER_MINUTE", 15)?,
            daily_limit: positive("DAILY_MAX_REQUESTS", 300)?,
            task_dir: PathBuf::from(setting("TASK_DATA_DIR", "data/tasks")),
            sales_source: SalesSource::from_env()?.map(Arc::new),
            google_hotels_snapshots: env::var_os("GRUN_GOOGLE_HOTELS_SNAPSHOTS")
                .filter(|path| !path.is_empty())
                .map(PathBuf::from),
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

fn loopback_url(name: &str, input: &str) -> Result<Url> {
    let url = Url::parse(input).with_context(|| format!("{name} tidak valid"))?;
    ensure!(
        url.scheme() == "http"
            && matches!(url.host_str(), Some("127.0.0.1" | "[::1]"))
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/v1/chat/completions"
            && url.query().is_none()
            && url.fragment().is_none(),
        "{name} harus berupa HTTP loopback dengan path /v1/chat/completions"
    );
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_endpoints_require_a_loopback_chat_path() {
        assert!(loopback_url("UJI", "http://127.0.0.1:3002/v1/chat/completions").is_ok());
        assert!(loopback_url("UJI", "https://api.example.com/v1/chat/completions").is_err());
        assert!(loopback_url("UJI", "http://127.0.0.1:3002/v1/chat/completions?forward=x").is_err());
    }
}
