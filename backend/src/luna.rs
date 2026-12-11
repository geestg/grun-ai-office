use crate::config::Config;
use anyhow::{Result, bail, ensure};
use futures_util::StreamExt;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::Duration;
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
    inference: Semaphore,
}

pub const MODEL: &str = "gpt-6-luna";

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
                ensure!(self.configured, "GPT-6 Luna belum dikonfigurasi untuk Rust. Atur GRUN_RUST_OPENAI_API_KEY.");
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
                let response = request.send().await
                    .map_err(|_| anyhow::anyhow!("GPT-6 Luna tidak dapat dihubungi atau melewati batas 5 menit."))?;
                ensure!(response.status().is_success(), "GPT-6 Luna HTTP {}.", response.status().as_u16());
                let mut bytes = response.bytes_stream();
                let mut line = Vec::new();
                let mut output = String::new();
                while let Some(chunk) = bytes.next().await {
                    let chunk = chunk?;
                    for part in chunk.split_inclusive(|&byte| byte == b'\n') {
                        ensure!(line.len() + part.len() <= MAX_LUNA_LINE, "Baris respons Luna terlalu besar.");
                        line.extend(part);
                        if part.ends_with(b"\n") {
                            if parse(&line, &mut output, events).await? { return Ok(output); }
                            line.clear();
                        }
                    }
                }
                if parse(&line, &mut output, events).await? { return Ok(output); }
                bail!("Respons Luna terputus. Silakan ulangi.")
            } => response,
        }
    }
}

async fn parse(
    line: &[u8],
    output: &mut String,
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
        "GPT-6 Luna mengembalikan kesalahan saat inferensi."
    );
    if let Some(text) = chunk["choices"][0]["delta"]["content"]
        .as_str()
        .filter(|s| !s.is_empty())
    {
        ensure!(
            output.len() + text.len() <= MAX_LUNA_OUTPUT,
            "Respons Luna terlalu besar."
        );
        output.push_str(&text);
        if let Some(events) = events {
            let _ = events.send(json!({ "t": text })).await;
        }
    }
    Ok(false)
}
