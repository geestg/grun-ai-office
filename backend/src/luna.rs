use crate::config::Config;
use anyhow::{Result, bail, ensure};
use futures_util::StreamExt;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tokio::sync::{Semaphore, SemaphorePermit, mpsc};
use tokio_util::sync::CancellationToken;

const MAX_LUNA_LINE: usize = 256 * 1024;
const MAX_LUNA_OUTPUT: usize = 128 * 1024;

#[derive(Clone, Deserialize, Serialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

impl ChatMessage {
    pub fn new(role: &str, content: String) -> Self {
        Self {
            role: role.into(),
            content,
        }
    }
}

pub struct Luna {
    client: Client,
    endpoint: Url,
    key: Option<String>,
    configured: bool,
    queue: Queue,
}

tokio::task_local! {
    /// Benar selama pekerjaan ini menjawab manager yang sedang menunggu.
    pub static MANAGER: bool;
}

/// Satu permintaan pada satu waktu. Tugas latar mengantre sendiri dulu, jadi manager paling lama menunggu permintaan yang
/// sedang berjalan dan satu tugas latar.
struct Queue {
    turn: Semaphore,
    background: Semaphore,
}

impl Queue {
    fn new() -> Self {
        Self { turn: Semaphore::new(1), background: Semaphore::new(1) }
    }

    async fn enter(&self, manager: bool) -> Result<(Option<SemaphorePermit<'_>>, SemaphorePermit<'_>)> {
        let line = if manager { None } else { Some(self.background.acquire().await?) };
        Ok((line, self.turn.acquire().await?))
    }
}

pub const MODEL: &str = "gpt-6-luna";
const NAME: &str = "GPT-6 Luna";

pub struct Call<'a> {
    pub system: String,
    pub messages: &'a [ChatMessage],
    pub tokens: u32,
    pub format: Option<Value>,
    pub cancel: &'a CancellationToken,
    /// ID tugas untuk mencocokkan permintaan browser dengan log provider.
    pub task: &'a str,
}

impl Luna {
    pub fn new(config: &Config) -> Result<Self> {
        Ok(Self {
            client: Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(300))
                .build()?,
            endpoint: config.luna_url.clone(),
            key: config.luna_key.clone(),
            configured: config.luna_configured(),
            queue: Queue::new(),
        })
    }

    pub async fn run(
        &self,
        call: Call<'_>,
        events: Option<&mpsc::Sender<Value>>,
    ) -> Result<String> {
        tokio::select! {
            _ = call.cancel.cancelled() => bail!("Tugas dibatalkan."),
            response = async {
                let _slot = self.queue.enter(MANAGER.try_with(|manager| *manager).unwrap_or(true)).await?;
                if !self.configured {
                    eprintln!("luna time={} task={} status=belum_dikonfigurasi", crate::store::timestamp(), call.task);
                    bail!("{NAME} belum dikonfigurasi. Isi GRUN_RUST_OPENAI_API_KEY pada backend lalu jalankan ulang.");
                }
                let mut messages = vec![ChatMessage::new("system", call.system)];
                messages.extend_from_slice(&call.messages);
                let mut body = json!({
                    "model": MODEL, "messages": messages, "stream": true, "store": false,
                    "reasoning_effort": "none", "max_completion_tokens": call.tokens,
                });
                if let Some(schema) = call.format {
                    body["response_format"] = json!({
                        "type": "json_schema",
                        "json_schema": {"name": "grun_result", "schema": schema}
                    });
                }
                let mut request = self.client.post(self.endpoint.clone()).json(&body);
                if let Some(key) = &self.key {
                    request = request.bearer_auth(key);
                }
                let started = Instant::now();
                let mut reply = Reply::default();
                let (mut http, mut request_id) = (0, None);
                let result = async {
                    let response = request.send().await
                        .map_err(|_| anyhow::anyhow!("{NAME} tidak dapat dihubungi atau melewati batas 5 menit."))?;
                    http = response.status().as_u16();
                    request_id = response.headers().get("x-request-id")
                        .and_then(|value| value.to_str().ok()).map(str::to_owned);
                    if !response.status().is_success() {
                        return Err(refusal(response).await);
                    }
                    let mut bytes = response.bytes_stream();
                    let mut line = Vec::new();
                    while let Some(chunk) = bytes.next().await {
                        let chunk = chunk.map_err(|_| anyhow::anyhow!("Koneksi ke {NAME} terputus. Silakan ulangi."))?;
                        for part in chunk.split_inclusive(|&byte| byte == b'\n') {
                            ensure!(line.len() + part.len() <= MAX_LUNA_LINE, "Baris respons {NAME} terlalu besar.");
                            line.extend(part);
                            if part.ends_with(b"\n") {
                                if reply.parse(&line, events).await? { return Ok(()); }
                                line.clear();
                            }
                        }
                    }
                    if reply.parse(&line, events).await? { return Ok(()); }
                    bail!("Respons {NAME} terputus. Silakan ulangi.")
                }.await;
                // Tanpa isi pesan. ID respons, ID permintaan, dan nama model berasal dari provider.
                eprintln!(
                    "luna time={} task={} status={} http={http} model={} response_id={} request_id={} messages={} output_chars={} ms={}",
                    crate::store::timestamp(), call.task, if result.is_ok() { "ok" } else { "gagal" },
                    reply.model.as_deref().unwrap_or("-"), reply.id.as_deref().unwrap_or("-"),
                    request_id.as_deref().unwrap_or("-"), messages.len(),
                    reply.text.chars().count(), started.elapsed().as_millis(),
                );
                // Provider boleh menambahkan tanggal rilis, misalnya gpt-6-luna-2026-11-01.
                ensure!(
                    result.is_err() || reply.model.as_deref().is_none_or(|model| {
                        model.strip_prefix(MODEL).is_some_and(|rest| rest.is_empty() || rest.starts_with("-20"))
                    }),
                    "Provider menjawab dengan model selain {MODEL}."
                );
                result.map(|()| reply.text)
            } => response,
        }
    }
}

#[derive(Default)]
struct Reply {
    text: String,
    id: Option<String>,
    model: Option<String>,
}

impl Reply {
    async fn parse(
        &mut self,
        line: &[u8],
        events: Option<&mpsc::Sender<Value>>,
    ) -> Result<bool> {
        let Some(data) = std::str::from_utf8(line)?.trim_end().strip_prefix("data:") else {
            return Ok(false);
        };
        if data.trim_start() == "[DONE]" {
            return Ok(true);
        }
        let chunk: Value = serde_json::from_str(data)?;
        ensure!(
            chunk.get("error").is_none(),
            "{NAME} mengembalikan kesalahan saat inferensi."
        );
        for (slot, key) in [(&mut self.id, "id"), (&mut self.model, "model")] {
            if slot.is_none() {
                *slot = chunk[key].as_str().map(str::to_owned);
            }
        }
        if let Some(text) = chunk["choices"][0]["delta"]["content"]
            .as_str()
            .filter(|s| !s.is_empty())
        {
            ensure!(
                self.text.len() + text.len() <= MAX_LUNA_OUTPUT,
                "Respons {NAME} terlalu besar."
            );
            self.text.push_str(text);
            if let Some(events) = events {
                let _ = events.send(json!({ "t": text })).await;
            }
        }
        Ok(false)
    }
}

/// Penyebab penolakan dalam bahasa pengguna. Teks asli provider bisa memuat potongan key, jadi tidak diteruskan.
fn refusal_text(status: u16, code: &str) -> String {
    let cause = match (status, code) {
        (401, _) => "key backend ditolak OpenAI",
        (403, _) => "key backend tidak punya akses",
        (404, _) => "model gpt-6-luna tidak tersedia untuk key backend",
        (429, "insufficient_quota") => "kuota OpenAI habis",
        (429, _) => "batas permintaan OpenAI tercapai, coba lagi sebentar",
        (500.., _) => "layanan OpenAI sedang terganggu",
        _ => "permintaan ditolak OpenAI",
    };
    format!("{NAME} HTTP {status}: {cause}.")
}

async fn refusal(mut response: reqwest::Response) -> anyhow::Error {
    let status = response.status().as_u16();
    let mut body = Vec::new();
    while let Ok(Some(chunk)) = response.chunk().await {
        body.extend_from_slice(&chunk);
        if body.len() > 64 * 1024 {
            break;
        }
    }
    let body: Value = serde_json::from_slice(&body).unwrap_or_default();
    anyhow::anyhow!(refusal_text(status, body["error"]["code"].as_str().unwrap_or_default()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusals_name_the_cause() {
        assert!(refusal_text(401, "invalid_api_key").contains("key backend ditolak"));
        assert!(refusal_text(429, "insufficient_quota").contains("kuota"));
        assert!(refusal_text(429, "rate_limit_exceeded").contains("batas permintaan"));
        assert!(refusal_text(503, "").contains("terganggu"));
    }
}
