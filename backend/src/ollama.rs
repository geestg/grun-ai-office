use crate::{config::Config, roster::Agent};
use anyhow::{Result, bail, ensure};
use futures_util::StreamExt;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::sync::{Semaphore, mpsc};
use tokio_util::sync::CancellationToken;

const MAX_OLLAMA_LINE: usize = 256 * 1024;
const MAX_OLLAMA_OUTPUT: usize = 128 * 1024;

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

pub struct Ollama {
    client: Client,
    endpoint: Url,
    leader: String,
    team: String,
    context: u32,
    think: bool,
    inference: Semaphore,
}

#[derive(Deserialize)]
struct Chunk {
    message: Option<ChunkMessage>,
    #[serde(default)]
    done: bool,
    error: Option<String>,
}

#[derive(Deserialize)]
struct ChunkMessage {
    content: Option<String>,
}

pub struct Call<'a> {
    pub agent: &'a Agent,
    pub system: String,
    pub messages: &'a [ChatMessage],
    pub tokens: u32,
    pub format: Option<Value>,
    pub cancel: &'a CancellationToken,
}

impl Ollama {
    pub fn new(config: &Config) -> Result<Self> {
        Ok(Self {
            client: Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(300))
                .build()?,
            endpoint: config.ollama_url.clone(),
            leader: config.leader_model.clone(),
            team: config.team_model.clone(),
            context: config.model_context,
            think: config.think,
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
                let mut messages = vec![ChatMessage::new("system", call.system)];
                messages.extend_from_slice(call.messages);
                let temperature = if call.format.is_some() { 0.0 } else { 0.5 };
                let mut body = json!({
                    "model": if call.agent.leader { &self.leader } else { &self.team },
                    "messages": messages, "stream": true, "think": self.think, "keep_alive": "5m",
                    "options": { "num_predict": call.tokens, "num_ctx": self.context, "temperature": temperature },
                });
                if let Some(format) = call.format { body["format"] = format; }
                let response = self.client.post(self.endpoint.clone()).json(&body).send().await
                    .map_err(|_| anyhow::anyhow!("Ollama tidak dapat dihubungi atau melewati batas 5 menit."))?;
                ensure!(response.status().is_success(), "Ollama HTTP {}. Periksa layanan dan model lokal.", response.status().as_u16());
                let mut bytes = response.bytes_stream();
                let mut line = Vec::new();
                let mut output = String::new();
                while let Some(chunk) = bytes.next().await {
                    let chunk = chunk?;
                    for part in chunk.split_inclusive(|&byte| byte == b'\n') {
                        ensure!(line.len() + part.len() <= MAX_OLLAMA_LINE, "Baris respons Ollama terlalu besar.");
                        line.extend(part);
                        if part.ends_with(b"\n") {
                            if parse(&line, &mut output, events).await? { return Ok(output); }
                            line.clear();
                        }
                    }
                }
                if parse(&line, &mut output, events).await? { return Ok(output); }
                bail!("Respons Ollama terputus. Silakan ulangi.")
            } => response,
        }
    }
}

async fn parse(
    line: &[u8],
    output: &mut String,
    events: Option<&mpsc::Sender<Value>>,
) -> Result<bool> {
    if line.iter().all(u8::is_ascii_whitespace) {
        return Ok(false);
    }
    let chunk: Chunk = serde_json::from_slice(line)?;
    ensure!(
        chunk.error.is_none(),
        "Ollama mengembalikan kesalahan saat inferensi."
    );
    if let Some(text) = chunk
        .message
        .and_then(|m| m.content)
        .filter(|s| !s.is_empty())
    {
        ensure!(
            output.len() + text.len() <= MAX_OLLAMA_OUTPUT,
            "Respons Ollama terlalu besar."
        );
        output.push_str(&text);
        if let Some(events) = events {
            let _ = events.send(json!({ "t": text })).await;
        }
    }
    Ok(chunk.done)
}
