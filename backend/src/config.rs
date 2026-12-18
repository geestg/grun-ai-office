use anyhow::{Context, Result, bail, ensure};
use reqwest::Url;
use std::{collections::HashSet, env, path::PathBuf};

pub struct Config {
    pub port: u16,
    pub access_code: String,
    pub visual_room_codes: Option<[String; 2]>,
    pub origins: HashSet<String>,
    pub public_url: String,
    pub luna_url: Url,
    pub luna_key: Option<String>,
    pub max_tokens: u32,
    pub rate_limit: usize,
    pub daily_limit: usize,
    pub task_dir: PathBuf,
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
        let luna_url = match mock {
            Some(url) => mock_url(&url)?,
            None => Url::parse(LUNA_ENDPOINT)?,
        };
        let access_code = env::var("ACCESS_CODE").unwrap_or_default();
        let visual_codes = [
            env::var("GRUN_OFFICE_SALES_CODE").unwrap_or_default(),
            env::var("GRUN_OFFICE_OPERATIONS_CODE").unwrap_or_default(),
        ];
        let hermes_codes = [
            env::var("GRUN_HERMES_SALES_TOKEN").unwrap_or_default(),
            env::var("GRUN_HERMES_OPERATIONS_TOKEN").unwrap_or_default(),
        ];
        let visual_room_codes = (visual_codes[0] != visual_codes[1]
            && visual_codes.iter().all(|code| {
                code.len() >= 32 && code.bytes().all(|b| b.is_ascii_graphic())
                    && code != &access_code && !hermes_codes.contains(code)
            })).then_some(visual_codes);
        Ok(Self {
            port,
            origins,
            public_url: public_url.trim_end_matches('/').into(),
            access_code,
            visual_room_codes,
            luna_url,
            luna_key,
            max_tokens: positive("MAX_TOKENS", 1500)?,
            rate_limit: positive("RATE_PER_MINUTE", 15)?,
            daily_limit: positive("DAILY_MAX_REQUESTS", 300)?,
            task_dir: PathBuf::from(setting("TASK_DATA_DIR", "data/tasks")),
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
        "Endpoint mock harus menggunakan HTTP loopback"
    );
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_requires_a_loopback_chat_endpoint() {
        assert!(mock_url("http://127.0.0.1:3002/v1/chat/completions").is_ok());
        assert!(mock_url("https://api.example.com/v1/chat/completions").is_err());
        assert!(mock_url("http://127.0.0.1:3002/v1/chat/completions?forward=x").is_err());
    }
}
