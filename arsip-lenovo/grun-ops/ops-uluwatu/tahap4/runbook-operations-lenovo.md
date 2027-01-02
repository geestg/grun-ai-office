# Runbook Operations & Performance — Lenovo

Diperbarui 15 Des 2026. Hanya untuk ruang Operations (port 9121, Rust 3001). Jangan menyentuh home, token, plugin, endpoint, atau branch milik Sales. Tidak ada sumber nyata, jadwal, atau cron sampai persetujuan Tahap 4 ada (`permintaan-keputusan.md`).

## 1. Aturan tetap

- Hentikan proses **hanya** lewat PID file (`~/grun-ops/run/*.pid`) yang dicocokkan dengan `ss -ltnp`. Jangan memakai pgrep, pkill, atau pencocokan environ.
- Jangan membaca, mencetak, atau menyalin `.env`, token, tiket, key, atau isi log gateway (log gateway berisi tiket login).
- Jangan memicu Hermes update, Hermes Market, Connections, atau Share with Nous.
- Push hanya ke branch milik Operations, tanpa force. Tidak ada merge tanpa review Laptop 1. Tidak ada @mention di PR.

## 2. Lokasi

| Hal | Lokasi |
|---|---|
| Worktree ruang Operations | `~/src/grun-ai-office-ops` (branch `operations-performance`) |
| Worktree biner Rust yang berjalan | `~/src/grun-ai-office-ops-rust` (branch lokal `ops/rust-fixture-path`, 24594f0) |
| Worktree PR Rust | `~/src/grun-ai-office-ops-rustpr` (branch `ops/rust-fixture-file`, PR #4) |
| Home Hermes Operations (SOUL.md, config.yaml, state.db) | `~/.local/share/grun-hermes/operations-performance` (privat, di luar Git) |
| Skrip runtime | `~/grun-ops/run-rust-ops.sh`, `~/grun-ops/run-ops-only.sh` |
| Skrip uji Tahap 3 | `~/grun-ops/ops-uluwatu/tahap3/` (`ganti_fixture.sh`, `restart_gateway.sh`, `kirim_chat.py`, `nilai_sesi.py`) |
| PID file | `~/grun-ops/run/rust-ops.pid`, `~/grun-ops/run/gateway-ops.pid` |
| Cadangan SOUL/config | `~/grun-ops/state-backup-<tanggal-jam>-<versi>/` |
| Proposal SOUL | `~/grun-ops/proposals/2026-12-15-SOUL.v4*.md` |
| Status sesi | `~/grun-ops/ops-uluwatu/status-sesi.md` |

Dashboard: `http://127.0.0.1:9121/` (login lewat tiket 60 detik dari `bash ~/grun-ops/new-ops-ticket.sh`; jangan menempel tiket di chat atau log).

## 3. Menjalankan setelah reboot (T6: autostart lewat systemd user)

**Status T6: TERTUTUP (lokal), 15 Des 2026.** Uji reboot operator (`wsl --shutdown` → buka Ubuntu) lulus: unit aktif 16 detik setelah boot, journal "Rust dijalankan"/"Gateway dijalankan" (PID baru = PID file = ss), HTTP 9121 = 200, laporan Rust fixture `derived/lengkap`, SIAP 0 tool call dengan hash prompt a34e5e87. Bukti: `status-sesi.md` §27 (penutup).

**Otomatis:** unit `~/.config/systemd/user/grun-ops.service` (enabled, tanpa linger) menjalankan `~/grun-ops/start-ops.sh` saat sesi WSL user pertama dibuka. Skrip ini idempoten: komponen hanya dijalankan bila port 3001/9121 kosong, lalu PID file diisi dari ss. Tanpa linger, WSL harus dibuka dulu (terminal Ubuntu); unit tidak menyalakan WSL sendiri.

- Status: `systemctl --user status grun-ops.service` dan `journalctl --user -u grun-ops --no-pager -o cat` (hanya baris "sudah jalan/dijalankan" dan PID; tanpa tiket atau token).
- Jalankan manual (aman saat runtime hidup): `systemctl --user start grun-ops.service` atau `~/grun-ops/start-ops.sh`.
- Unit `oneshot` + `RemainAfterExit=yes`: setelah sukses statusnya tetap `active`. Untuk menjalankan cek lagi: `systemctl --user restart grun-ops.service`. Ini **tidak** me-restart Rust atau gateway yang sudah jalan (`KillMode=process`, skrip hanya mendeteksi).
- Matikan autostart: `systemctl --user disable grun-ops.service`.

**Uji reboot manual (dilakukan operator, bukan dari sesi Claude, karena `wsl --shutdown` mematikan semua sesi WSL):**
1. Simpan pekerjaan, lalu tutup semua terminal WSL/Ubuntu, termasuk sesi Claude Code dan VS Code Remote-WSL.
2. Di PowerShell Windows: `wsl --shutdown`. Tunggu beberapa detik; `wsl --list --running` harus kosong.
3. Buka terminal Ubuntu dan tunggu ±15 detik (Rust ~1 detik, gateway ~10 detik).
4. Cek:
   ```bash
   systemctl --user is-active grun-ops.service          # active
   ss -ltnp 'sport = :3001'; ss -ltnp 'sport = :9121'   # keduanya LISTEN
   cat ~/grun-ops/run/rust-ops.pid ~/grun-ops/run/gateway-ops.pid   # = pid di ss
   curl -s -o /dev/null -w '%{http_code}\n' http://127.0.0.1:9121/  # 200
   journalctl --user -u grun-ops -b --no-pager -o cat   # "Rust dijalankan", "Gateway dijalankan"
   ```
5. Bila gagal: `systemctl --user status grun-ops.service`, lalu jalankan `~/grun-ops/start-ops.sh` manual. Log Rust/gateway ada di `~/grun-ops/run/*.log` (mode 600; log gateway berisi tiket, jangan dibaca atau disalin).

**Manual (cadangan):** jalankan dari shell yang memuat `~/grun-ops/env.sh` (lewat `.bashrc`), bukan dari `/mnt/d`.

1. Rust dengan fixture turunan lengkap:
   `bash ~/grun-ops/ops-uluwatu/tahap3/ganti_fixture.sh derived/lengkap`
   (skrip memeriksa PID file = ss pada :3001, menghentikan proses lama, menjalankan `run-rust-ops.sh` dengan `GRUN_OPS_FIXTURE=derived/lengkap`, lalu menulis PID file).
2. Gateway Hermes Operations:
   `bash ~/grun-ops/ops-uluwatu/tahap3/restart_gateway.sh`
   (HTTP 503 beberapa detik pertama, lalu 200).
3. Verifikasi:
   - `ss -ltnp 'sport = :3001'` dan `ss -ltnp 'sport = :9121'` cocok dengan kedua PID file;
   - `sha256sum ~/.local/share/grun-hermes/operations-performance/SOUL.md | cut -c1-8` = **3585f76e** (SOUL v4j);
   - kirim SIAP (bagian 4), lalu periksa hash prompt **a34e5e87** dan 0 tool call.

## 4. Uji chat terprogram (setara browser)

```bash
cd ~/grun-ops/ops-uluwatu/tahap3
~/src/hermes-agent/.venv/bin/python -I kirim_chat.py "Balas hanya SIAP"
~/src/hermes-agent/.venv/bin/python -I kirim_chat.py "Apa prioritas operasional hari ini di Morning Board?"
python3 -I nilai_sesi.py <stored_session_id> --teks --fixture ~/src/grun-ai-office-ops/rooms/operations-performance/fixtures/derived/<skenario>.json > /tmp/jawaban.txt
python3 -I cek_derived.py /tmp/jawaban.txt ~/src/grun-ai-office-ops/rooms/operations-performance/fixtures/derived/<skenario>.json
```

- `kirim_chat.py` hanya mencetak `stored_session_id`, status, dan durasi; tiket dan token tidak pernah dicetak.
- `nilai_sesi.py` membaca state.db secara read-only: hash prompt, model, tool call, durasi, token, isi tool == fixture, dan pemeriksaan cepat enam bagian.
- `cek_derived.py` (mode 600, jalankan dengan `python3 -I`) membaca keluaran `nilai_sesi.py --teks` dan file derived skenario yang sama. Ia mencocokkan urutan ID di bagian 1 (tiga teratas) dan bagian 2 dengan `derived.priority`, dan sel skor bagian 2 ("sistem → efektif, pita; cap 6") dengan `cases[].derived`. Keluarannya satu baris JSON dengan `masalah` dan `hasil` (`lulus` atau `gagal`). Untuk SIAP (tanpa tool call) skrip ini tidak dipakai.
- Ganti skenario dengan `ganti_fixture.sh derived/<skenario>`. Selalu kembalikan ke `derived/lengkap` setelah uji.
- Nilai terhadap `fixtures/expected/<skenario>.json` (harus_disebut dan tidak_boleh).

## 5. Mengubah atau memasang SOUL

1. Buat proposal di `~/grun-ops/proposals/`. Periksa pemindai Hermes (`agent.prompt_builder._scan_context_content`): hasil harus "tidak ditandai".
2. Cadangkan: `mkdir ~/grun-ops/state-backup-$(date +%Y%m%d-%H%M)-<versi>` dan salin `SOUL.md` dan `config.yaml` ke sana.
3. Salin proposal ke `SOUL.md` home Operations, lalu `restart_gateway.sh`.
4. Uji: SIAP + skenario yang relevan. Bila lulus, sinkronkan ke `rooms/operations-performance/prompts/briefing-template.md` (blok ````text) dan field `soul` di `profile.example.yaml`. Isinya harus = SOUL.md tanpa baris judul `# Operations & Performance` dan baris kosong. Jalankan tes, lalu commit.
5. Bila gagal: salin kembali SOUL.md dari folder cadangan, lalu restart gateway.

`hermes/configure.py` hanya menulis SOUL.md untuk home baru. Di Asus atau home yang sudah ada, pasang manual dengan cadangan.

## 6. Tes repo

```bash
cd ~/src/grun-ai-office-ops
node --test rooms/operations-performance/                       # ruang: 24/24
node rooms/operations-performance/fixtures/build-derived.mjs --check
CARGO_NET_OFFLINE=true npm test
```

Bila `derive.mjs` atau fixture berubah: `node rooms/operations-performance/fixtures/build-derived.mjs` lalu commit `derived/`.

## 7. Kegagalan yang diketahui

| Gejala | Penanganan |
|---|---|
| Gateway HTTP 503 setelah start | Tunggu ±5 detik (gateway sedang start) |
| PID file tidak sama dengan ss | Jangan menghentikan apa pun; periksa manual proses yang memegang port |
| Hash prompt tidak berubah setelah ganti SOUL | Gateway belum di-restart; jalankan `restart_gateway.sh` |
| Rust 503 untuk Operations | File fixture >32 KiB, JSON rusak, `room` salah, atau `synthetic` bukan true; periksa `GRUN_OPS_FIXTURE` |
| Sesi dibuat di /mnt/d tanpa env.sh | Hook tidak berjalan; buka shell baru dari home |
| UI tidak menampilkan tool call (T2) | Bukti dari state.db lewat `nilai_sesi.py` |

## 8. Langkah lanjut PR

### PR #3 — `operations-performance` → `main` (draft)
Menunggu PR #2 (`rust-core` → `main`) di-merge. Sebelum itu jangan ubah PR #3.

Setelah PR #2 di-merge:
1. `cd ~/src/grun-ai-office-ops && git fetch origin`
2. `git merge origin/main` (tanpa rebase, tanpa force). Selesaikan konflik hanya di `rooms/operations-performance/`.
3. Pastikan diff hanya ruang Operations: `git diff --stat origin/main...HEAD` → semua path di bawah `rooms/operations-performance/`.
4. Jalankan semua tes (bagian 6).
5. `git push origin operations-performance` (tanpa force).
6. `gh pr ready 3 -R geestg/grun-ai-office`. Jangan merge.

### PR #4 — `ops/rust-fixture-file` → `main` (draft)
Hanya `backend/src/hermes.rs` dan `test/hermes.test.js`. Merge menunggu review Laptop 1. Setelah PR #4 masuk `main`, runtime Lenovo bisa memakai biner dari `main`, dan branch lokal `ops/rust-fixture-path` tidak diperlukan lagi.

## 9. Tahap 4

Tidak ada akses data nyata sampai `tahap4/permintaan-keputusan.md` dijawab dan persetujuan tertulis per sumber diterima.
