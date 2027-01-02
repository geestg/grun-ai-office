mod access_log;
mod b2b;
mod briefing;
mod clock;
mod company_drive;
mod config;
mod consent;
mod coordinator_report;
mod decisions;
mod google_hotels;
mod hermes;
mod http;
mod luna;
mod modules;
mod on_the_books;
mod parity;
mod people;
mod planner;
mod reporting;
mod reports;
mod roster;
mod runtime;
mod sales_blocks;
mod sales_production;
mod sales_scope;
mod sales_v3;
mod snapshots;
mod sources;
mod store;
mod studies;
mod supabase_sales;
mod vhp;

use anyhow::{Context, Result};
use std::net::{Ipv4Addr, SocketAddr};
use tokio::net::TcpListener;

/// Kode keluar `--briefing-daily` bila sesinya ditolak. scripts/briefing_job.py berhenti mengulang pada kode ini.
const REFUSED: i32 = 77;

fn read_sources(config: &config::Config) -> sources::Sources {
    sources::Sources {
        sales: config.sales_source.clone(),
        hotels: config.google_hotels_snapshots.clone(),
        forecast: config.vhp_forecast.clone(),
        crm: config.sales_crm.clone(),
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    // Konektor VHP memakai konfigurasi privatnya sendiri, terpisah dari server dan briefing.
    if let Some((action, rest)) = args.split_first().filter(|(action, _)| action.starts_with("--vhp-")) {
        print!("{}", vhp::command(action, rest, chrono::Utc::now().with_timezone(&sales_production::WITA))?);
        return Ok(());
    }
    let mut config = config::Config::load()?;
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
        // Hanya jumlah catatan, tanpa nama atau nilai.
        [action] if action == "--sales-crm-check" => {
            let today = chrono::Utc::now().with_timezone(&sales_production::WITA).date_naive();
            let pipeline = read_sources(&config).pipeline(today).context(b2b::UNAVAILABLE)??;
            println!("{} catatan terbaca, {} isian tidak terbaca, usang {} hari.",
                pipeline.deals.len(), pipeline.unread, pipeline.stale_days(today).unwrap_or(0));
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
        // Satu kali jalan untuk penjadwal: selalu membaca sumber, dan aman diulang.
        [action] if action == "--briefing-daily" => {
            anyhow::ensure!(
                config.official_briefings.is_none(),
                "Kantor ini mengikuti briefing resmi, jadi tidak menerbitkan versi sendiri."
            );
            let now = chrono::Utc::now().with_timezone(&sales_production::WITA);
            let sources = read_sources(&config);
            let briefings = briefing::Briefings::new(&config.task_dir);
            let stored = briefings
                .refresh(now, |date| briefing::Collected::read(&sources, &briefings.snapshots, date, now))?;
            println!("{}", stored.job_report(now));
            if let Some(code) = config.sales_source.as_ref().filter(|_| stored.refresh_failed).and_then(|source| source.refused()) {
                eprintln!("Supabase menolak sesi pembaca ({code}). Angka terakhir dipertahankan sampai login ulang.");
                std::process::exit(REFUSED);
            }
            // Kode keluar gagal membuat systemd mengulang; briefing terakhir tetap tersimpan.
            anyhow::ensure!(!stored.refresh_failed, "Sebagian sumber gagal dibaca. Angka terakhir dipertahankan.");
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
            "Gunakan --google-hotels-plan TANGGAL_WITA, --google-hotels-replay FILE, --company-drive-check, --supabase-ro-refresh, --briefing-daily, atau --publish-company-report ID_TUGAS."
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
    let sources = (!config.access_code.is_empty()).then(|| read_sources(&config));
    let runtime = runtime::Runtime::new(
        store,
        luna,
        config.max_tokens,
        sources,
        std::mem::take(&mut config.consent),
        briefing::Briefings::new(&config.task_dir).following(config.official_briefings.take()),
        reports::Library::new(&config.task_dir),
        decisions::Ledger::new(&config.task_dir),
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
