# Rencana C7: pindah runtime ke worktree operations-performance (BELUM DIJALANKAN, menunggu persetujuan)
Disusun 14 Des 2026 ±10:00 WITA.

## Temuan pemblokir
1. hermes/launch.sh (identik di 94375e4 dan 2477811) memanggil hermes/register_rooms.py pada setiap launch.
   Skrip itu MEMBACA dan MENULIS home sales-marketing: config.yaml (model), .env (hapus baris lama + cek OPENAI_API_KEY),
   profile.yaml (display_name), cek SOUL.md, dan mengatur symlink profil. -> Sesuai instruksi: launcher ini TIDAK dijalankan.
2. Home Operations: gateway.multiplex_profiles: true dan symlink profiles/sales-marketing -> home Sales.
   Gateway yang berjalan sekarang (PID 827) melayani dua profil: ada dua proses report_mcp.py (937 dan 975).
   Gateway ini saya nyalakan 09:15 lewat run-lenovo-launcher.sh, sebelum aturan baru berlaku.
3. Rust (backend/src/hermes.rs) mengembalikan 503 untuk semua ruang kalau token Sales atau Operations kurang dari 32 karakter atau keduanya sama.
   rust.env memuat token Sales asli.

## Proses yang dihentikan (SIGTERM, tunggu, cek port kosong)
- Gateway Hermes PID 827 (anak 937, 938, 975 ikut berhenti), asal rust-core.
- Rust PID 766 (biner ~/src/grun-ai-office/backend/target/debug, rust-core 94375e4).

## Persiapan home Operations (hanya home Operations; backup dulu ke ~/grun-ops/state-backup-20261214-<jam>/)
- Backup config.yaml Operations.
- gateway.multiplex_profiles: true -> false.
- Pindahkan symlink profiles/sales-marketing ke folder backup. Yang dipindah hanya symlink-nya; isi home Sales tidak tersentuh.
- mcp_servers.grun_reports.args: ganti path report_mcp.py ke ~/src/grun-ai-office-ops/hermes/report_mcp.py (isinya identik).

## Skrip lokal baru [PENYIMPANGAN LOKAL], di ~/grun-ops, tidak masuk Git
- run-rust-ops.sh: cd ~/src/grun-ai-office-ops; GRUN_HERMES_FIXTURE=1 PORT=3001 TASK_DATA_DIR=~/grun-ops/rust-tasks;
  GRUN_HERMES_OPERATIONS_TOKEN diambil dari config.yaml Operations (bukan dari rust.env);
  GRUN_HERMES_SALES_TOKEN = placeholder acak 48 karakter per launch (token Sales asli tidak dimuat);
  exec backend/target/debug/grun-ai-office (biner worktree, sudah dibangun oleh npm test).
- run-ops-only.sh: sama dengan hermes/launch.sh tanpa register_rooms.py:
  HERMES_HOME=home Operations, HERMES_WEBAPP_DIST=~/src/hermes-agent/apps/desktop/dist-webapp,
  unset OPENAI_*/OLLAMA_*/LOCAL_LLM_URL, cd ~/src/hermes-agent, exec .venv/bin/hermes webapp --no-open --skip-build.
  Log mode 600 (berisi tiket login).
- Branding: tidak perlu diterapkan ulang. Checkout Hermes 2e0157d dan dist-webapp tetap sama, hermes/branding identik.

## Verifikasi sesudah start
- ss: 3001 dan 9121 LISTEN, 11434 kosong. GET 9121 menjawab 200.
- Hanya satu report_mcp.py, path dari worktree. lsof pada PID gateway tidak membuka path sales-marketing.
- Model Operations gpt-6-luna (log gateway). Installer plugin bawaan tidak berjalan.
- Uji token sisi Operations: 200 / 401 / 401.
- Dampak: dashboard Lenovo hanya menampilkan Operations. Ruang Sales hilang dari sidebar Lenovo; isinya tidak diubah.

## Kembali ke kondisi semula
Hentikan kedua skrip, kembalikan config.yaml dan symlink dari backup, lalu jalankan run-rust.DARURAT-menyentuh-sales.sh dan run-lenovo-launcher.DARURAT-menyentuh-sales.sh (minta ketik YA).
