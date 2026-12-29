use crate::config::Config;
use anyhow::{Result, bail, ensure};
use futures_util::StreamExt;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tokio::sync::{Semaphore, mpsc};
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
    model: String,
    local: bool,
    name: String,
    inference: Semaphore,
}

pub const MODEL: &str = "gpt-6-luna";

/// Konteks bawaan Ollama. Prompt yang lebih panjang dipotong Ollama tanpa pemberitahuan,
/// jadi riwayat lama dilepas di sini dan pesan yang tetap terlalu panjang ditolak.
const LOCAL_CONTEXT_TOKENS: usize = 4096;
const CHARS_PER_TOKEN: f64 = 2.8;

fn fit_local(system: &str, messages: &[ChatMessage], tokens: u32) -> Result<usize> {
    let budget = (LOCAL_CONTEXT_TOKENS.saturating_sub(tokens as usize) as f64 * CHARS_PER_TOKEN)
        as usize;
    let mut used = system.chars().count();
    let mut first = messages.len();
    for message in messages.iter().rev() {
        used += message.content.chars().count();
        if used > budget {
            break;
        }
        first -= 1;
    }
    ensure!(
        first < messages.len(),
        "Pesan terlalu panjang untuk model lokal. Persingkat lalu kirim lagi."
    );
    Ok(first)
}

pub struct Call<'a> {
    pub system: String,
    pub messages: &'a [ChatMessage],
    pub tokens: u32,
    pub format: Option<Value>,
    pub cancel: &'a CancellationToken,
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
            name: if config.local_model {
                format!("Model lokal {}", config.model)
            } else {
                "GPT-6 Luna".into()
            },
            model: config.model.clone(),
            local: config.local_model,
            inference: Semaphore::new(1),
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
                let _slot = self.inference.acquire().await?;
                let name = &self.name;
                ensure!(self.configured, "GPT-6 Luna belum dikonfigurasi untuk Rust. Atur GRUN_RUST_OPENAI_API_KEY.");
                let first = if self.local { fit_local(&call.system, call.messages, call.tokens)? } else { 0 };
                let mut messages = vec![ChatMessage::new("system", call.system)];
                messages.extend_from_slice(&call.messages[first..]);
                let mut body = json!({
                    "model": self.model, "messages": messages, "stream": true, "store": false,
                    "reasoning_effort": "none", "max_completion_tokens": call.tokens,
                });
                if self.local {
                    // Bawaan model ini (suhu 1, penalti 1,5) terlalu bebas untuk menyalin angka.
                    body["temperature"] = json!(0.2);
                    body["presence_penalty"] = json!(0);
                }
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
                let result = async {
                    let response = request.send().await
                        .map_err(|_| anyhow::anyhow!("{name} tidak dapat dihubungi atau melewati batas 5 menit."))?;
                    ensure!(response.status().is_success(), "{name} HTTP {}.", response.status().as_u16());
                    let mut bytes = response.bytes_stream();
                    let mut line = Vec::new();
                    while let Some(chunk) = bytes.next().await {
                        let chunk = chunk.map_err(|_| anyhow::anyhow!("Koneksi ke {name} terputus. Silakan ulangi."))?;
                        for part in chunk.split_inclusive(|&byte| byte == b'\n') {
                            ensure!(line.len() + part.len() <= MAX_LUNA_LINE, "Baris respons {name} terlalu besar.");
                            line.extend(part);
                            if part.ends_with(b"\n") {
                                if reply.parse(&line, name, events).await? { return Ok(()); }
                                line.clear();
                            }
                        }
                    }
                    if reply.parse(&line, name, events).await? { return Ok(()); }
                    bail!("Respons {name} terputus. Silakan ulangi.")
                }.await;
                if self.local {
                    // Tanpa isi pesan. ID respons dan nama model berasal dari provider.
                    eprintln!(
                        "model time={} status={} model={} response_id={} messages={} output_chars={} ms={}",
                        crate::store::timestamp(), if result.is_ok() { "ok" } else { "gagal" },
                        reply.model.as_deref().unwrap_or("-"), reply.id.as_deref().unwrap_or("-"),
                        messages.len(), reply.text.chars().count(), started.elapsed().as_millis(),
                    );
                    ensure!(
                        result.is_err() || reply.model.as_deref() == Some(self.model.as_str()),
                        "Provider lokal menjawab dengan model yang berbeda dari {}.", self.model
                    );
                }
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
        name: &str,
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
            "{name} mengembalikan kesalahan saat inferensi."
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
                "Respons {name} terlalu besar."
            );
            self.text.push_str(text);
            if let Some(events) = events {
                let _ = events.send(json!({ "t": text })).await;
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_context_drops_old_turns_and_rejects_an_oversized_request() {
        let message = |length: usize| ChatMessage::new("user", "a".repeat(length));
        assert_eq!(fit_local("s", &[message(9000), message(900)], 600).unwrap(), 1);
        assert_eq!(fit_local("s", &[message(900), message(900)], 600).unwrap(), 0);
        assert!(fit_local("s", &[message(900), message(12_000)], 600).is_err());
    }
}
