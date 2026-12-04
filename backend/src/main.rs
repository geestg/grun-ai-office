mod config;
mod http;
mod ollama;
mod planner;
mod roster;
mod runtime;
mod store;

use anyhow::{Context, Result};
use std::net::{Ipv4Addr, SocketAddr};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<()> {
    let config = config::Config::load()?;
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, config.port));
    let listener = TcpListener::bind(address)
        .await
        .context("Port GRÜN AI Office tidak dapat digunakan")?;
    let ollama = ollama::Ollama::new(&config)?;
    let store = store::Store::open(config.task_dir.clone())?;
    let runtime = runtime::Runtime::new(store, ollama, config.max_tokens);
    let app = http::app(config, runtime);
    println!("GRÜN AI Office · Rust · http://{address}");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}
