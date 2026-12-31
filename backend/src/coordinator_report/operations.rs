use crate::sales_production::WITA;
use chrono::DateTime;
use serde_json::Value;
use std::fmt::Write;

const MISSING: &str = "belum tersedia";
const MISSING_ROLE: &str = "peran belum tersedia";

pub(super) fn briefing(out: &mut String, report: &Value) {
    writeln!(
        out,
        "**Briefing Operations — {}**\n\nTanggal bisnis: {} · Dibaca: {}\n\nSumber data: \"{}\"",
        text(&report["property"]),
        text(&report["business_date"]),
        time(&report["read_at"]),
        text(&report["source"])
    )
    .unwrap();
    let priorities: Vec<_> = items(&report["derived"]["priority"])
        .filter_map(|id| case_for(report, id))
        .collect();
    daily(out, report, &priorities);
    incidents(out, report, &priorities);
    checkouts(out, report);
    readiness(out, report);
    indicators(out, report);
    gaps_and_decisions(out, report, &priorities);
}

fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn sources(report: &Value) -> impl Iterator<Item = &Value> {
    report["sources"]
        .as_object()
        .into_iter()
        .flat_map(|s| s.values())
}

fn text(value: &Value) -> &str {
    value.as_str().filter(|s| !s.is_empty()).unwrap_or(MISSING)
}

fn datum(value: &Value) -> String {
    if let Value::Number(number) = value {
        return number.to_string();
    }
    text(value).to_owned()
}

fn confirmed(value: &Value, note: &Value) -> String {
    if value.as_f64() == Some(0.0) {
        return text(note).to_owned();
    }
    datum(value)
}

fn time(value: &Value) -> String {
    value
        .as_str()
        .and_then(|v| DateTime::parse_from_rfc3339(v).ok())
        .map(|at| {
            at.with_timezone(&WITA)
                .format("%Y-%m-%d %H:%M WITA")
                .to_string()
        })
        .unwrap_or_else(|| MISSING.to_owned())
}

fn source_title<'a>(report: &'a Value, key: &'a Value) -> &'a str {
    let id = text(key);
    report["sources"][id]["title"].as_str().unwrap_or(id)
}

fn last_available(source: &Value) -> String {
    time(
        source
            .get("last_success")
            .filter(|v| v.is_string())
            .unwrap_or(&source["last_updated"]),
    )
}

fn closure_evidence(report: &Value, case: &Value) -> Option<String> {
    let evidence = &case["closure_evidence"];
    let reference = evidence["ref"].as_str()?;
    Some(format!(
        "\"{}\" · {reference}",
        source_title(report, &evidence["source"])
    ))
}

fn role(value: &Value) -> &str {
    value
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or(MISSING_ROLE)
}

fn case_for<'a>(report: &'a Value, id: &Value) -> Option<&'a Value> {
    let id = id.as_str()?;
    items(&report["cases"]).find(|case| case["id"] == id)
}

fn row<const N: usize>(out: &mut String, columns: [&str; N]) {
    out.push('|');
    for column in columns {
        write!(
            out,
            " {} |",
            column.replace(['\r', '\n'], " ").replace('|', "\\|")
        )
        .unwrap();
    }
    out.push('\n');
}

fn table<const N: usize>(out: &mut String, columns: [&str; N]) {
    row(out, columns);
    row(out, ["---"; N]);
}

fn daily(out: &mut String, report: &Value, priorities: &[&Value]) {
    out.push_str("\n## 1. Ringkasan harian\n\n");
    for case in priorities.iter().take(3) {
        writeln!(
            out,
            "- {} · {} · {} · Pemilik: {}",
            text(&case["id"]),
            text(&case["category"]),
            text(&case["derived"]["status"]),
            role(&case["senior_owner"])
        )
        .unwrap();
    }
    if priorities.is_empty() {
        out.push_str("- Tidak ada prioritas tercatat.\n");
    }

    let overdue: Vec<_> = sources(report)
        .filter(|source| source["derived"]["freshness"] != "terkini")
        .map(|source| {
            format!(
                "\"{}\" ({}, terakhir {})",
                text(&source["title"]),
                text(&source["derived"]["freshness"]),
                last_available(source)
            )
        })
        .collect();
    let shown = if overdue.is_empty() {
        "tidak ada".to_owned()
    } else {
        overdue.join(" · ")
    };
    writeln!(out, "- Sumber tidak terkini: {shown}").unwrap();
}

fn incidents(out: &mut String, report: &Value, priorities: &[&Value]) {
    out.push_str("\n## 2. Guest Happiness dan insiden layanan\n");
    if priorities.is_empty() {
        writeln!(
            out,
            "\n{}",
            text(&report["derived"]["cases_confirmed_note"])
        )
        .unwrap();
    }
    for case in priorities {
        let d = &case["derived"];
        let cap = if d["cap_applied"] == true {
            " · cap 6"
        } else {
            ""
        };
        writeln!(
            out,
            "\n#### {} · {}\n",
            text(&case["id"]),
            text(&case["category"])
        )
        .unwrap();
        writeln!(
            out,
            "- Kamar: {} · Status: {} · Skor [USULAN]: {} → {} ({}){cap} · Insiden terbuka: {}\n- Pemilik senior: {} · Tenggat: {}",
            text(&case["room_code"]), text(&d["status"]), datum(&case["system_score"]),
            datum(&d["effective_score"]), text(&d["band"]), datum(&d["open_incidents"]),
            role(&case["senior_owner"]), time(&case["deadline"])
        ).unwrap();
        for incident in items(&case["incidents"]) {
            let status = match incident["open"].as_bool() {
                Some(true) => "terbuka",
                Some(false) => "tertutup",
                None => MISSING,
            };
            let gap = if incident["in_gos"] == false {
                " · tidak ada di catatan insiden GOS"
            } else {
                ""
            };
            writeln!(
                out,
                "- {} · {status} · \"{}\" · {}{gap}",
                text(&incident["id"]),
                source_title(report, &incident["source"]),
                time(&incident["logged_at"])
            )
            .unwrap();
        }
        for action in items(&case["actions_recorded"]) {
            writeln!(out, "- [Tercatat] {}", text(action)).unwrap();
        }
        if let Some(evidence) = closure_evidence(report, case) {
            writeln!(out, "- [Tercatat] Bukti penutupan: {evidence}").unwrap();
        }
        for proposal in items(&d["escalation"]) {
            writeln!(out, "- [USULAN] {}", text(proposal)).unwrap();
        }
        if let Some(note) = d["referee_note"].as_str() {
            writeln!(out, "- [USULAN] {note}").unwrap();
        }
        if d["senior_owner_overdue"] == true {
            out.push_str("- [USULAN] Pemilik senior terlambat.\n");
        }
    }
}

fn checkouts(out: &mut String, report: &Value) {
    out.push_str("\n## 3. Check-out dan follow-up\n\n");
    let Some(checkouts) = report["checkouts"].as_array() else {
        out.push_str("Data check-out belum tersedia.\n");
        return;
    };
    if checkouts.is_empty() {
        out.push_str("Tidak ada entri check-out di fixture.\n");
        return;
    }
    table(
        out,
        [
            "Check-out",
            "Kasus",
            "Berangkat",
            "Skor check-out",
            "Solved-by / Check-out-by / Follow-up-by",
            "Status follow-up [USULAN]",
            "Bukti penutupan",
        ],
    );
    for checkout in checkouts {
        let case = case_for(report, &checkout["case_id"]).unwrap_or(&Value::Null);
        let evidence = closure_evidence(report, case);
        let roles = ["solved_by", "checkout_by", "followup_by"].map(|key| role(&case[key]));
        row(
            out,
            [
                text(&checkout["id"]),
                text(&checkout["case_id"]),
                text(&checkout["departure"]),
                &datum(&checkout["checkout_score"]),
                &roles.join(" / "),
                text(&checkout["derived"]["followup_status"]),
                evidence.as_deref().unwrap_or(MISSING),
            ],
        );
    }
}

fn readiness(out: &mut String, report: &Value) {
    out.push_str("\n## 4. Kesiapan dan hari sibuk\n\n");
    let readiness = &report["readiness"];
    let d = &report["derived"]["readiness"];
    let source = &report["sources"][text(&readiness["source"])];
    let roster = &report["sources"][text(&readiness["roster_source"])];
    writeln!(
        out,
        "- Sumber beban: \"{}\" · Sinkron: {}",
        source_title(report, &readiness["source"]),
        time(&source["last_updated"])
    )
    .unwrap();
    for (key, label) in [
        ("in_house", "Tamu menginap"),
        ("arrivals", "Kedatangan"),
        ("departures", "Keberangkatan"),
    ] {
        writeln!(
            out,
            "- {label}: {}",
            confirmed(&d[key], &d["confirmed_note"][key])
        )
        .unwrap();
    }
    write!(
        out,
        "- Jadwal: \"{}\" · {}",
        source_title(report, &readiness["roster_source"]),
        text(&d["roster"])
    )
    .unwrap();
    if let Some(until) = roster["covers_until"].as_str() {
        write!(out, " · sampai {until}").unwrap();
    }
    out.push_str("\n\n");
    let days = &readiness["days"];
    if items(days).next().is_none() {
        out.push_str("Rasio per tanggal: belum tersedia.\n");
        return;
    }
    table(
        out,
        [
            "Tanggal",
            "Tamu sarapan ÷ server",
            "Kamar keluar ÷ agen",
            "Kamar dibersihkan ÷ stylist",
            "Level [USULAN]",
        ],
    );
    for day in items(days) {
        let derived = &day["derived"];
        let ratio = |numerator: &str, denominator: &str, key: &str| {
            let result = &derived[key];
            if result.is_number() && day[numerator].is_number() && day[denominator].is_number() {
                format!("{} ÷ {} = {result}", day[numerator], day[denominator])
            } else {
                MISSING.to_owned()
            }
        };
        row(
            out,
            [
                text(&day["date"]),
                &ratio("breakfast_guests", "servers", "breakfast_per_server"),
                &ratio("rooms_out", "desk_agents", "desk_per_agent"),
                &ratio("rooms_to_clean", "stylists", "housekeeping_per_stylist"),
                text(&derived["level"]),
            ],
        );
    }
    out.push('\n');
    for day in items(days) {
        if let Some(note) = day["derived"]["staff_note"].as_str() {
            writeln!(out, "- {} · {note}", text(&day["date"])).unwrap();
        }
    }
}

fn unit_value(value: &Value, unit: &Value) -> String {
    if !value.is_number() {
        return datum(value);
    }
    match unit.as_str() {
        Some("%") => format!("{value}%"),
        Some("IDR") => format!("IDR {value}"),
        Some(unit) => format!("{value} {unit}"),
        None => value.to_string(),
    }
}

fn indicators(out: &mut String, report: &Value) {
    out.push_str("\n## 5. Indikator Operations\n\n");
    table(
        out,
        [
            "Indikator",
            "Rumus atau definisi",
            "Pembilang",
            "Penyebut",
            "Nilai",
            "Target",
            "Periode",
            "Sumber / status",
        ],
    );
    let raw_indicators = &report["indicators"];
    let derived = &report["derived"]["indicators"];
    for (key, label, numerator, denominator) in [
        ("review_rate", "Tingkat ulasan", "reviews", "checkouts"),
        (
            "spend_per_guest_day",
            "Belanja per tamu per hari",
            "spend_idr",
            "guest_nights",
        ),
        (
            "meals_per_guest_night",
            "Makan per malam tamu",
            "meals",
            "guest_nights",
        ),
        ("low_reviews", "Ulasan rendah", "count", ""),
        ("incidents_logged", "Insiden tercatat", "count", ""),
    ] {
        let raw = &raw_indicators[key];
        let d = &derived[key];
        let value = &d["value"];
        let (numerator, denominator, shown) = if value.is_null() {
            (MISSING.to_owned(), MISSING.to_owned(), MISSING.to_owned())
        } else if value.is_object() {
            let count = confirmed(&value["count"], &d["confirmed_note"]["count"]);
            let (field, label) = if key == "low_reviews" {
                ("unanswered", "belum dijawab")
            } else {
                ("without_solved_by", "tanpa solved-by")
            };
            let other = confirmed(&value[field], &d["confirmed_note"][field]);
            (
                count.clone(),
                "—".to_owned(),
                format!("{count} · {label}: {other}"),
            )
        } else {
            let numerator_unit = if key == "spend_per_guest_day" {
                &raw["unit"]
            } else {
                &Value::Null
            };
            (
                unit_value(&raw[numerator], numerator_unit),
                datum(&raw[denominator]),
                unit_value(value, &raw["unit"]),
            )
        };
        let mut evidence = if raw["source"].is_array() {
            items(&raw["source"])
                .map(|source| format!("\"{}\"", source_title(report, source)))
                .collect::<Vec<_>>()
                .join(" + ")
        } else {
            format!("\"{}\"", source_title(report, &raw["source"]))
        };
        write!(evidence, " · {}", text(&d["status"])).unwrap();
        if let Some(reason) = d["reason"].as_str() {
            write!(evidence, " · {reason}").unwrap();
        }
        let definition = raw["formula"]
            .as_str()
            .or_else(|| raw["definition"].as_str())
            .unwrap_or("Jumlah entri GOS dan jumlah tanpa solved-by");
        row(
            out,
            [
                label,
                definition,
                &numerator,
                &denominator,
                &shown,
                &unit_value(&raw["target"], &raw["unit"]),
                text(&raw["period"]),
                &evidence,
            ],
        );
    }
    let monthly = &raw_indicators["spend_per_guest_day_month"];
    let monthly_value = items(&report["conflicts"])
        .filter(|conflict| conflict["subject"] == "indicators.spend_per_guest_day")
        .flat_map(|conflict| items(&conflict["values"]))
        .find(|entry| entry["source"] == monthly["source"] && monthly["source"].is_string());
    if let Some(entry) = monthly_value {
        row(
            out,
            [
                "Belanja per tamu per hari · Morning Report",
                text(&monthly["formula"]),
                &unit_value(&monthly["spend_idr"], &monthly["unit"]),
                &datum(&monthly["guest_nights"]),
                &unit_value(&entry["value"], &monthly["unit"]),
                "—",
                text(&monthly["period"]),
                &format!(
                    "\"{}\" · perlu verifikasi definisi",
                    source_title(report, &monthly["source"])
                ),
            ],
        );
    }
}

fn gaps_and_decisions(out: &mut String, report: &Value, priorities: &[&Value]) {
    out.push_str("\n## 6. Kekosongan data dan keputusan\n\n");
    table(out, ["Sumber", "Status", "Terakhir tersedia", "Alasan"]);
    for source in sources(report) {
        row(
            out,
            [
                &format!("\"{}\"", text(&source["title"])),
                text(&source["derived"]["freshness"]),
                &last_available(source),
                source["error"].as_str().unwrap_or("—"),
            ],
        );
    }
    out.push('\n');
    for gap in items(&report["derived"]["gaps"]) {
        writeln!(out, "- {}", text(gap)).unwrap();
    }
    for case in priorities {
        let d = &case["derived"];
        let missing: Vec<_> = items(&d["missing"])
            .filter_map(|key| match key.as_str()? {
                "senior_owner" => Some("pemilik senior"),
                "deadline" => Some("tenggat"),
                "solved_by" => Some("solved-by"),
                "checkout_by" => Some("check-out-by"),
                "followup_by" => Some("follow-up-by"),
                "closure_evidence" => Some("bukti penutupan"),
                _ => None,
            })
            .collect();
        if !missing.is_empty() {
            writeln!(
                out,
                "- {} · Belum tersedia: {}.",
                text(&case["id"]),
                missing.join(", ")
            )
            .unwrap();
        }
        if d["claim_without_evidence"] == true {
            writeln!(
                out,
                "- {} · Klaim selesai tercatat, bukti penutupan belum tersedia.",
                text(&case["id"])
            )
            .unwrap();
        }
    }
    for conflict in items(&report["conflicts"]) {
        let values = items(&conflict["values"])
            .map(|entry| {
                format!(
                    "\"{}\": {}",
                    source_title(report, &entry["source"]),
                    datum(&entry["value"])
                )
            })
            .collect::<Vec<_>>()
            .join(" · ");
        writeln!(
            out,
            "- Perlu verifikasi · {} · {values}",
            text(&conflict["note"])
        )
        .unwrap();
    }
    out.push_str("\n**[Keputusan diperlukan]**\n\n");
    let mut has_decisions = false;
    for case in priorities
        .iter()
        .filter(|case| case["derived"]["status"] == "masih terbuka")
    {
        has_decisions = true;
        writeln!(
            out,
            "- {} · Apakah tingkat pemberian perlu ditetapkan? · {MISSING_ROLE}",
            text(&case["id"])
        )
        .unwrap();
    }
    for conflict in items(&report["conflicts"]) {
        has_decisions = true;
        writeln!(
            out,
            "- Data mana yang menjadi acuan untuk {}? · {MISSING_ROLE}",
            text(&conflict["subject"])
        )
        .unwrap();
    }
    if !has_decisions {
        out.push_str("Tidak ada keputusan kasus yang tercatat.\n");
    }
    out.push_str("\n[USULAN] Aturan skor, prioritas, penutupan, eskalasi, dan ambang kesiapan belum dikonfirmasi pemilik proses.\n");
}
