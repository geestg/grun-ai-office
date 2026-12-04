use anyhow::{Context, Result, bail, ensure};
use reqwest::Url;
use std::{collections::HashSet, env, path::PathBuf};

pub struct Config {
    pub port: u16,
    pub access_code: String,
    pub origins: HashSet<String>,
    pub public_url: String,
    pub ollama_url: Url,
    pub leader_model: String,
    pub team_model: String,
    pub max_tokens: u32,
    pub model_context: u32,
    pub think: bool,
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
        Ok(Self {
            port,
            origins,
            public_url: public_url.trim_end_matches('/').into(),
            access_code: env::var("ACCESS_CODE").unwrap_or_default(),
            ollama_url: ollama_url(&setting("LOCAL_LLM_URL", "http://127.0.0.1:11434"))?,
            leader_model: local_model("MODEL_LEADER")?,
            team_model: local_model("MODEL_TEAM")?,
            max_tokens: positive("MAX_TOKENS", 1500)?,
            model_context: positive("OLLAMA_CONTEXT", 8192)?,
            think: env::var("OLLAMA_THINK").as_deref() == Ok("true"),
            rate_limit: positive("RATE_PER_MINUTE", 15)?,
            daily_limit: positive("DAILY_MAX_REQUESTS", 300)?,
            task_dir: PathBuf::from(setting("TASK_DATA_DIR", "data/tasks")),
        })
    }
}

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

fn local_model(name: &str) -> Result<String> {
    let full = setting(name, "local:qwen3.5:9b-q4_K_M");
    let model = full.strip_prefix("local:").unwrap_or("");
    let lowercase = model.to_ascii_lowercase();
    ensure!(
        !model.is_empty() && !lowercase.ends_with(":cloud") && !lowercase.ends_with("-cloud"),
        "{name} harus memakai model Ollama lokal"
    );
    Ok(model.into())
}

fn ollama_url(input: &str) -> Result<Url> {
    let base = input.trim_end_matches('/');
    let base = base.strip_suffix("/v1").unwrap_or(base);
    let url = Url::parse(base).context("LOCAL_LLM_URL tidak valid")?;
    ensure!(
        url.scheme() == "http"
            && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none(),
        "Endpoint Ollama harus menggunakan HTTP loopback"
    );
    Ok(url.join("api/chat")?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_keeps_requests_on_loopback() {
        assert_eq!(
            ollama_url("http://127.0.0.1:11434/v1/").unwrap().as_str(),
            "http://127.0.0.1:11434/api/chat"
        );
        assert!(ollama_url("https://api.example.com").is_err());
        assert!(ollama_url("http://localhost:11434?forward=x").is_err());
    }
}
