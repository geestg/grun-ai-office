# Laporan akhir Lenovo — Operations & Performance (15 Des 2026)

```text
GRÜN AI Office — Operations & Performance — Lenovo

Branch, SHA aktual, dan versi Hermes:
  - operations-performance @ 1d69c14 (di GitHub; PR #3 draft → main)
  - ops/rust-fixture-file @ ed12430 (di GitHub; PR #4 draft → main; hanya hermes.rs + test/hermes.test.js)
  - ops/rust-fixture-path @ 24594f0 (lokal saja; sumber biner Rust yang berjalan di Lenovo)
  - main @ 8b28686; rust-core (Asus) tidak diubah
  - Hermes Agent vgit.2e0157d (2026.9.24, stable)

Model efektif dan alamat dashboard tanpa tiket:
  - gpt-6-luna (profile default, source local, toolset hanya mcp__grun_reports__read_room_report)
  - http://127.0.0.1:9121/ (login lewat tiket 60 detik; tiket tidak dicatat)

Tahap 1 — Chat, tool call, durasi, dan pemisahan ruang:
  - Chat Luna lulus di browser Lenovo dan lewat jalur webapp terprogram yang setara browser
    (hash prompt, toolset, dan model sama dengan sesi browser).
  - Tool call: satu panggilan read_room_report per briefing; SIAP tanpa tool call (T1 tertutup).
  - Durasi: SIAP 2–4 s; Morning Board 8–17 s (1.200–2.100 token keluar, ±US$0,002 per briefing).
  - Pemisahan ruang (D9): token Ops → operations-performance 200; Ops → ruang lain 401; tanpa token 401.
    Sesi GUI dibatasi lewat disabled_toolsets dan tool_search off (T8 tertutup).

Tahap 2 — Matriks acuan, sumber, dan definisi indikator:
  - rooms/operations-performance/docs/matriks-sumber.md: enam blok briefing → sumber usulan, pemilik,
    periode, kolom, status akses; selisih definisi antar-sumber dicatat terpisah.
  - docs/aturan-untuk-konfirmasi.md: aturan Guest Happiness §1–§10 untuk dikonfirmasi pemilik proses.
  - prompts/briefing-template.md: template enam bagian + SOUL ruang.
  - Indikator: tingkat ulasan, belanja per tamu per hari, makan per malam tamu, ulasan rendah,
    insiden tercatat (rumus, pembilang, penyebut, target, periode, sumber).

Tahap 3 — Hasil uji fixture per skenario:
  - SOUL final v4j (sha8 3585f76e, hash prompt a34e5e87), di repo (168c142) dan terpasang.
  - Skor, pita, cap, prioritas, rasio kesiapan, dan status indikator dihitung kode (derive.mjs),
    bukan model. Sumber gagal dibaca / tidak ada laporan = null + alasan; sumber terlambat = historis.
  - SIAP lulus (0 tool) | lengkap 7/7 kriteria | kosong 2/2 ("0 kasus terbuka (terkonfirmasi)")
    | gagal-dibaca lulus | terlambat lulus | insiden-terbuka-tanpa-bukti lulus | bertentangan lulus.
  - Tes repo: ruang 24/24, derived sinkron, npm test lulus; uji mutasi ditangkap tes.

Tahap 4 — Sumber yang disetujui, briefing yang diuji, dan penerimaan:
  - Belum ada sumber yang disetujui; tidak ada data nyata yang dibaca.
  - Permintaan keputusan untuk pemilik proses: ~/grun-ops/ops-uluwatu/tahap4/permintaan-keputusan.md
    (aturan [USULAN], sumber resmi per blok, periode uji, kolom ke Luna, kolom disamarkan,
    lokasi data mentah, format persetujuan tertulis per sumber).

Hasil restart dan petunjuk reproduksi:
  - Restart gateway di tengah uji tidak mengubah jawaban (konsisten).
  - Setelah reboot runtime jalan otomatis (T6 tertutup lokal, 15 Des 2026): unit systemd user
    grun-ops.service (tanpa linger) menjalankan start-ops.sh saat Ubuntu dibuka. Uji reboot operator
    (wsl --shutdown): unit aktif 16 detik setelah boot, Rust/gateway dijalankan dengan PID baru = PID
    file = ss, HTTP 9121 = 200, fixture derived/lengkap, SIAP 0 tool call (hash prompt a34e5e87).
    Bukti: status-sesi.md §27 (penutup).
  - Petunjuk (otomatis + cadangan manual): ~/grun-ops/ops-uluwatu/tahap4/runbook-operations-lenovo.md
    (§3; ganti_fixture.sh, restart_gateway.sh, kirim_chat.py, nilai_sesi.py; PID file + ss).
  - Runtime saat laporan: Rust (derived/lengkap) :3001 pid 436 dan gateway :9121 pid 607, PID file
    cocok dengan ss.

Perubahan lokal atau usulan perubahan repo untuk Asus:
  - PR #4: Rust membaca file fixture Operations dari env, hanya saat GRUN_HERMES_FIXTURE=1 dan
    ruang operations-performance; jalur Sales tidak berubah (diuji).
  - Usulan: hermes/configure.py --update-soul dengan cadangan; kirim_chat.py/nilai_sesi.py sebagai
    skrip regresi bersama; access log Rust (T5); pola autostart systemd user (T6,
    sudah tertutup lokal di Lenovo; usulan hanya bila dijadikan pola bersama); SQLite venv (T7);
    pola data turunan yang sama untuk fixture Sales.
  - Penyimpangan lokal: home Operations tanpa multiplex profil Sales; MCP menunjuk worktree Ops;
    biner Rust dari branch lokal ops/rust-fixture-path sampai PR #4 masuk main.

Status pilot:
  LULUS FIXTURE, PILOT RESMI TERTUNDA.

Keputusan atau akses yang masih dibutuhkan:
  - Pemilik proses: konfirmasi aturan [USULAN] §1–§10; peran pemutus tingkat pemberian; sumber resmi
    "0 kasus"; sumber resmi per blok; periode uji; kolom yang dikirim/disamarkan; lokasi data mentah;
    persetujuan tertulis per sumber; pencocokan satu briefing lengkap.
  - Laptop 1 / Glen: review PR #4 (hermes.rs) dan PR #3 (setelah PR #2 di-merge, PR #3 dijadikan
    ready for review); keputusan configure.py --update-soul.
  - Asus: merge PR #2 (rust-core → main) agar diff PR #3 hanya berisi rooms/operations-performance/.
```
