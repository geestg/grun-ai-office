//! Render dua laporan HTML dari keluaran JSON pilot_linkedin.
//! cargo run --locked --manifest-path backend/Cargo.toml --example pilot_linkedin_report -- data < data/pilot-linkedin.json

use anyhow::{Context, Result, ensure};
use grun_ai_office::linkedin_report::{Snapshot, render_reports};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[allow(dead_code)]
fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [folder] = args.as_slice() else {
        anyhow::bail!(
            "Berikan satu folder keluaran dan masukkan JSON pilot_linkedin melalui stdin."
        );
    };
    let folder = PathBuf::from(folder);
    let mut input = Vec::new();
    io::stdin().lock().take(262_145).read_to_end(&mut input)?;
    ensure!(
        input.len() <= 262_144,
        "JSON melebihi batas ukuran laporan."
    );
    let snapshot: Snapshot =
        serde_json::from_slice(&input).context("JSON pilot LinkedIn tidak valid.")?;
    let reports = render_reports(&snapshot)?;
    fs::create_dir_all(&folder)?;
    for (filename, html) in reports {
        let path = folder.join(filename);
        save(&path, &html)?;
        println!("{}", path.display());
    }
    Ok(())
}

fn save(path: &Path, html: &str) -> Result<()> {
    let mut temp = NamedTempFile::new_in(path.parent().context("Folder keluaran tidak valid.")?)?;
    temp.write_all(html.as_bytes())?;
    temp.persist(path)
        .context("Gagal menyimpan laporan HTML.")?;
    Ok(())
}
