# Usulan Tahap 2.5: jalur baca Luna untuk fixture Operations (draf, BELUM diimplementasi)

Disusun 14 Des 2026, Lenovo · Operations & Performance. Menunggu pilihan pemilik meja.

## Kondisi sekarang (worktree operations-performance, 2477811 + 5 commit lokal)
- Rust: `GET /api/hermes/rooms/{room}/report` (backend/src/hermes.rs). Isi fixture Operations di-*compile* ke biner lewat
  `include_str!("../fixtures/hermes-operations-report.json")`, yaitu satu Morning Board demo. Token per ruang (≥32 karakter, berbeda) dicek konstan-waktu. Ruang lain → 401.
- MCP: hermes/report_mcp.py, tool `read_room_report` tanpa parameter. Ia meneruskan **seluruh JSON** dari Rust (≤64 KiB) bila `room` cocok, jadi tidak perlu tahu skema isi.
- Fixture baru: rooms/operations-performance/fixtures/*.json (6 skenario, 3–7 KiB, masing-masing memuat `"room": "operations-performance"`, `"source": "Fixture sintetis"`) + expected/ + derive.mjs.
- Goal §2: "Gunakan Rust sebagai alat baca fixture". Goal §6: perubahan repo bersama disampaikan ke Asus sebelum publikasi.

## Opsi A — Handler MCP khusus Operations di rooms/operations-performance/ (tanpa Rust)
- **Isi:** rooms/operations-performance/mcp/ops_fixture_mcp.py, server MCP stdio dengan tool `read_room_report` (nama dan skema sama) yang membaca
  `fixtures/<GRUN_OPS_FIXTURE>.json`. Dipasang di config home Operations sebagai pengganti `grun_reports`
  (mcp_servers + platform_toolsets). Skenario diganti lewat env, lalu gateway direstart.
- **Kode bersama:** tidak ada. Hanya file ruang + config home Operations [PENYIMPANGAN LOKAL].
- **Dampak ke Sales:** tidak ada.
- **Jalur Rust:** **tidak lewat Rust.** Uji token/isolasi ruang (D9) tidak lagi mencakup jalur briefing, dan ini menyimpang dari Goal §2.
- **Rencana uji:** tes node/python untuk handler; D10 ulang; Tahap 3 per skenario (restart gateway per skenario); bukti tools dari request dump.
- **Risiko:** dua jalur baca berbeda (Morning Board demo lewat Rust, briefing lewat file). Ketika sumber nyata datang, jalur file harus dibuang.

## Opsi B — Rust membaca file fixture Operations yang ditunjuk env (perubahan bersama kecil) — **DIREKOMENDASIKAN**
- **Isi (kode bersama, branch terpisah dari operations-performance → PR draft ke rust-core):**
  - backend/src/hermes.rs: hanya untuk room `operations-performance` **dan** `GRUN_HERMES_FIXTURE=1`. Bila
    `GRUN_HERMES_OPERATIONS_FIXTURE_FILE` di-set, Rust membaca file itu (spawn_blocking, batas 32 KiB, JSON valid,
    `room == "operations-performance"`, `synthetic == true`). Gagal → 503, sehingga MCP memberi "Laporan ruang tidak tersedia dari Rust."
    Tanpa env → perilaku sekarang (include_str Morning Board demo).
  - Tidak ada perubahan pada cabang `sales-marketing`, token, route, report_mcp.py, launcher, atau Hermes.
- **Lenovo:** run-rust-ops.sh menerima `GRUN_OPS_FIXTURE=<skenario>` → mengekspor path absolut ke
  `rooms/operations-performance/fixtures/<skenario>.json`. Ganti skenario = restart Rust saja; gateway dan chat tetap.
- **Dampak ke Sales:** jalur kode Sales tidak tersentuh. Asus tetap perlu meninjau dan menjalankan regresi kedua ruang (AGENTS ruang).
- **Jalur Rust:** **tetap lewat Rust**, termasuk cek token. D9 tetap berlaku untuk jalur briefing.
- **Rencana uji:**
  1. Rust unit test: env tidak di-set → fixture lama; file valid → isi file; room salah / >32 KiB / JSON rusak / synthetic≠true → 503; token Sales ke Ops → 401.
  2. test/hermes.test.js: satu kasus tambahan dengan `GRUN_HERMES_OPERATIONS_FIXTURE_FILE` → MCP mengembalikan fixture skenario; kasus Sales tidak berubah.
  3. `npm test` + `node --test rooms/operations-performance/fixtures/`.
  4. Lenovo: D9 (200/401/401), D10 dengan skenario `lengkap`, lalu Tahap 3 per skenario. Jawaban Luna dinilai terhadap expected/ (harus_disebut / tidak_boleh).
- **Sebelum PR digabung:** Lenovo dapat menguji dari branch bersama lokal yang terpisah [PENYIMPANGAN LOKAL]. Push dan PR hanya dengan izin.

## Opsi C — Set fixture generik di Rust + parameter skenario di MCP (perubahan bersama besar)
- **Isi:** Rust membaca `GRUN_HERMES_FIXTURE_DIR/<room>/<scenario>.json` untuk semua ruang. Endpoint menerima `?scenario=`. report_mcp.py
  mendapat parameter opsional `scenario` (enum).
- **Dampak ke Sales:** jalur fixture Sales ikut berubah. Skema tool berubah untuk kedua ruang, sehingga plugin bukti Sales
  (grun-report-evidence) dan regresi Sales perlu ditinjau.
- **Jalur Rust:** tetap lewat Rust.
- **Rencana uji:** seperti B, ditambah regresi Sales penuh oleh Asus, ditambah uji bahwa Luna tidak memilih skenario sendiri tanpa diminta. Parameter baru membuka risiko T1 bentuk baru: model memanggil tool dengan argumen yang tidak diminta.
- **Kapan cocok:** bila Sales juga butuh banyak skenario fixture. Untuk pilot Operations, ini berlebihan.

## Perbandingan singkat
| | A (MCP lokal) | B (Rust + env, Ops saja) | C (Rust + skenario generik) |
|---|---|---|---|
| Kode bersama | tidak | kecil (hermes.rs) | sedang–besar (hermes.rs, report_mcp.py) |
| Lewat Rust / token | tidak | ya | ya |
| Dampak Sales | tidak ada | tidak ada di jalur kode; perlu review | ada |
| Ganti skenario | restart gateway | restart Rust | parameter tool |
| Siap untuk sumber nyata | jalur dibuang | Rust tetap titik baca | Rust tetap titik baca |

## Keputusan yang diminta
1. Pilih A, B, atau C.
2. Bila B atau C: boleh membuat branch bersama lokal dari operations-performance (mis. `ops-fixture-file`) dan menguji di Lenovo sebelum PR draft?
3. Apakah prompt ruang usulan (prompts/briefing-template.md §A) dipasang sebagai SOUL.md Operations bersamaan dengan Tahap 3?
