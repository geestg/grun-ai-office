mod access_log;
mod company_drive;
mod config;
mod consent;
mod coordinator_report;
mod google_hotels;
mod hermes;
mod http;
mod luna;
mod parity;
mod planner;
mod reporting;
mod roster;
mod runtime;
mod sales_blocks;
mod sales_production;
mod sales_scope;
mod sales_v3;
mod sources;
mod store;
mod supabase_sales;

use anyhow::{Context, Result};
use std::net::{Ipv4Addr, SocketAddr};
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<()> {
    let mut config = config::Config::load()?;
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [] => {}
        [action, day] if action == "--google-hotels-plan" => {
            println!("{}", google_hotels::plan(day.parse()?));
            return Ok(());
        }
        [action, fixture] if action == "--google-hotels-replay" => {
            println!(
                "{}",
                google_hotels::replay(&std::fs::read_to_string(fixture)?)?
            );
            return Ok(());
        }
        [action] if action == "--company-drive-check" => {
            let drive = company_drive::CompanyDrive::connect(&reporting::credential_path()?)?;
            println!("{}", drive.preflight()?);
            return Ok(());
        }
        [action] if action == "--supabase-ro-refresh" => {
            config
                .sales_source
                .as_ref()
                .context("Profil Supabase RO belum dikonfigurasi.")?
                .refresh_session()?;
            println!("Sesi Supabase RO diperbarui.");
            return Ok(());
        }
        [action, id] if action == "--publish-company-report" => {
            let task = store::Store::load(&config.task_dir, id)?
                .context("Tugas laporan tidak ditemukan.")?;
            anyhow::ensure!(
                task.status.state == store::Phase::Completed
                    && task.metadata.agent_id == "coordinator",
                "Tugas Koordinator belum selesai."
            );
            let evidence = task
                .reporting_evidence
                .as_ref()
                .context("Tugas tidak memiliki bukti Reporting Desk.")?;
            anyhow::ensure!(
                evidence.publishable(),
                "Publikasi memerlukan dokumen Drive yang dibaca dan Content yang direkonsiliasi."
            );
            let title = format!(
                "GRÜN AI Office - Sales & Marketing - {}.md",
                evidence.period.label()
            );
            let drive = company_drive::CompanyDrive::connect(&reporting::credential_path()?)?;
            println!(
                "{}",
                drive.publish(&evidence.period.key(), &title, &task.output())?
            );
            return Ok(());
        }
        _ => anyhow::bail!(
            "Gunakan --google-hotels-plan TANGGAL_WITA, --google-hotels-replay FILE, --company-drive-check, --supabase-ro-refresh, atau --publish-company-report ID_TUGAS."
        ),
    }
    let access = access_log::Sink::from_env().context("Access log tidak dapat dibuka")?;
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, config.port));
    let listener = TcpListener::bind(address)
        .await
        .context("Port GRÜN AI Office tidak dapat digunakan")?;
    let luna = luna::Luna::new(&config)?;
    let store = store::Store::open(config.task_dir.clone())?;
    // Data perusahaan hanya dibaca bila PIN kantor terpasang.
    let sources = (!config.access_code.is_empty()).then(|| sources::Sources {
        sales: config.sales_source.clone(),
        hotels: config.google_hotels_snapshots.clone(),
    });
    let runtime = runtime::Runtime::new(
        store,
        luna,
        config.max_tokens,
        sources,
        std::mem::take(&mut config.consent),
    );
    let app = http::app(config, runtime, access);
    println!("GRÜN AI Office · Rust · http://{address}");
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await?;
    Ok(())
}
