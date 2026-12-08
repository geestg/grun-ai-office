//! Pilot LinkedIn Organic melalui Windsor. Jalankan dari root repositori.
//! cargo run --locked --manifest-path backend/Cargo.toml --example pilot_linkedin -- live 2026-12-01 2026-12-03 14539215,89683553

use anyhow::{Result, bail};
use grun_ai_office::{linkedin, linkedin_export};
use std::{env, fs};

fn main() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let snapshot = match args.as_slice() {
        [mode] if mode == "demo" => linkedin_export::demo()?,
        [mode, input] if mode == "export" => linkedin_export::snapshot(&fs::read(input)?)?,
        [mode, input, windsor] if mode == "compare" => {
            let official = linkedin_export::snapshot(&fs::read(input)?)?;
            linkedin_export::compare(&official, &serde_json::from_slice(&fs::read(windsor)?)?)?
        }
        [mode, start, end, ids] if mode == "live" => linkedin::run(start, end, ids)?,
        _ => bail!(
            "Gunakan demo, export INPUT.json, compare INPUT.json WINDSOR.json, atau live AWAL AKHIR ID1,ID2."
        ),
    };
    println!("{}", serde_json::to_string_pretty(&snapshot)?);
    Ok(())
}
