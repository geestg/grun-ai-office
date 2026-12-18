# C8 & D9: runtime Operations dari worktree (14 Des 2026, WITA)

## Perubahan yang dilakukan (disetujui)
- 10:35 backup: /home/grun/grun-ops/state-backup-20261214-1035 (config.yaml asli sha8 1b4a4de6, profiles/ dengan symlink sales-marketing, tidak diikuti).
- 10:35 SIGTERM gateway 827 (anak 937/938/975 ikut berhenti) dan Rust 766, asal rust-core. Port 3001/9121 kosong.
- 10:36 config.yaml Operations: gateway.multiplex_profiles=false; MCP args -> ~/src/grun-ai-office-ops/hermes/report_mcp.py;
  GRUN_HERMES_ROOM_TOKEN dirotasi (48 karakter, sha8 baru 9b379bd1, sha8 lama c77f52fc). Mode 600.
- 10:36 symlink profiles/sales-marketing dipindah ke /home/grun/grun-ops/state-backup-20261214-1035/symlink-sales-marketing.moved (hanya symlink; home Sales tidak dibaca/ditulis).
- [PENYIMPANGAN LOKAL] ~/grun-ops/run-rust-ops.sh dan ~/grun-ops/run-ops-only.sh (mode 700, di luar Git).
- rust.env TIDAK dipakai lagi oleh skrip Ops; isinya tidak diubah (token Ops di sana kini usang).

## C8 [TERVERIFIKASI] 10:36–10:37
- Rust PID 13716, exe ~/src/grun-ai-office-ops/backend/target/debug/grun-ai-office (2477811), log run/rust-ops-20261214-1036.log.
- Gateway PID 13786 (supervisor 13889, report_mcp 13888 dari worktree), port 9121, log logs/hermes-ops-only-20261214-1036.log (berisi tiket, mode 600).
- GET 9121 -> 200; GET 3001 -> 200; 11434 kosong; installer plugin bawaan tidak berjalan.
- Hanya 1 report_mcp.py (sebelumnya 2). fd gateway dan anaknya: 0 path sales-marketing.
- Model Operations: provider openai-api, default gpt-6-luna (config). .env: 1 baris OPENAI_API_KEY, mode 600 (nilai tidak dibaca).
- Env Rust: GRUN_HERMES_OPERATIONS_TOKEN len 48 (sha8 cocok dengan config), GRUN_HERMES_SALES_TOKEN = placeholder acak len 48, berbeda dari token Ops; tidak ditulis ke file.

## D9 [TERVERIFIKASI] lulus fixture, 10:37 (d9-uji-token-*.txt)
- Ops -> operations-performance 200 (Morning Board demo, source "Fixture sintetis").
- Ops -> ruang lain 401. Tanpa token -> 401. Token Ops lama -> 401 (rotasi efektif).

## Pemulihan ke kondisi sebelum C7
1. Hentikan: kill -TERM 13786 13716 (atau: pkill -f 'hermes_cli.main .*gateway run'; pkill -f 'grun-ai-office-ops/backend/target').
2. Kembalikan config: cp -a /home/grun/grun-ops/state-backup-20261214-1035/config.yaml ~/.local/share/grun-hermes/operations-performance/config.yaml
   (token lama, multiplex true, MCP ke ~/src/grun-ai-office).
3. Kembalikan symlink: mv -T /home/grun/grun-ops/state-backup-20261214-1035/symlink-sales-marketing.moved ~/.local/share/grun-hermes/operations-performance/profiles/sales-marketing
4. Jalankan cara lama di dua terminal WSL terpisah (foreground, bukan &), masing-masing meminta ketik YA: bash ~/grun-ops/run-rust.DARURAT-menyentuh-sales.sh, lalu bash ~/grun-ops/run-lenovo-launcher.DARURAT-menyentuh-sales.sh
   (catatan: cara lama menjalankan register_rooms.py, yang menulis ke home Sales; melanggar aturan meja).

## Skrip lama diamankan (14 Des 10:50)
- run-rust.sh -> run-rust.DARURAT-menyentuh-sales.sh; run-lenovo-launcher.sh -> run-lenovo-launcher.DARURAT-menyentuh-sales.sh.
- Baris awal: peringatan + wajib ketik "YA" di terminal interaktif (tanpa tty langsung batal). Asli: state-backup-20261214-1035/*.asli.
- new-ops-ticket.sh: menyebut runtime normal + nama skrip darurat, dan berhenti bila 9121 belum berjalan (backup .bak-1051).
- 11:02: run-ops-hermes.sh -> run-ops-hermes.DARURAT-menyentuh-sales.sh (konfirmasi YA). Bukan bagian prosedur pemulihan.

## [PENYIMPANGAN LOKAL] Pembatasan toolset (14 Des 11:18). Backup: /home/grun/grun-ops/state-backup-20261214-1118-toolset
- Perubahan A (pembatasan toolset): agent.disabled_toolsets = [desktop_ui, catalog, project]. Snapshot config.sesudah-A.yaml (sha8 822d6ab7).
  Alasan: sesi GUI selalu mendapat CLIENT_SURFACE_TOOLSETS di luar platform_toolsets (T8).
- Perubahan B (terpisah, T3): tools.tool_search.enabled = off. Snapshot config.sesudah-B.yaml (sha8 7abc9d5a), sama dengan Sales di configure.py.
- platform_toolsets (cli/api_server/webapp = [grun_reports]) dan multiplex=false tidak berubah.
- run-ops-only.sh: opsi GRUN_OPS_DUMP_REQUESTS=1 -> HERMES_DUMP_REQUESTS=1 (backup run-ops-only.sh.bak-1120).
- 11:18 gateway 13786 dihentikan (SIGTERM). Insiden kecil: pola pgrep -f ikut cocok dengan shell perintah itu sendiri, sehingga shell ikut berhenti sebelum start.
  Tidak ada dampak lain; Rust 13716 tetap berjalan. Untuk ke depan dipakai pola '[h]ermes_cli...'.
- Gateway baru PID 15817 (report_mcp 15919) via GRUN_OPS_DUMP_REQUESTS=1 run-ops-only.sh; log logs/hermes-ops-only-20261214-1118.log.
- D9 ulang 11:18:57: 200 / 401 / 401 (d9-uji-token-toolset-*.txt). npm test dengan profile.example.yaml baru: lulus.
- Membatalkan hanya B: cp /home/grun/grun-ops/state-backup-20261214-1118-toolset/config.sesudah-A.yaml ke config.yaml, lalu restart gateway.
  Membatalkan A+B: cp /home/grun/grun-ops/state-backup-20261214-1118-toolset/config.sebelum.yaml, lalu restart gateway (kill -TERM PID gateway; bash ~/grun-ops/run-ops-only.sh).
