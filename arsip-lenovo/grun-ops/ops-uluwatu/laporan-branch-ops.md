# Laporan branch Operations — Lenovo (14 Des 2026, diperbarui 11:40 WITA)

Cakupan: Operations & Performance saja, pilot GRÜN Uluwatu. Tidak ada yang dibaca, ditulis, atau diuji di meja Sales.

## 1. Checkout, worktree, branch
| Item | Nilai |
|---|---|
| Checkout Asus (tidak diubah) | ~/src/grun-ai-office, rust-core 94375e4. origin/rust-core 5071882 (3 commit di depan) tidak ditarik dan tidak dipakai |
| Worktree Operations | ~/src/grun-ai-office-ops, branch operations-performance, mengikuti origin/operations-performance |
| SHA lokal | 657ccd7 (1 commit lokal di atas 2477811, belum di-push) |
| SHA origin/operations-performance | 2477811af69cc4afb2f5d7d6d41eec8395b5a1d3 (fetch 11:3x) |
| Selisih dari 2477811 | 1 commit lokal (657ccd7), 0 commit baru di origin |

## 2. AGENTS.md dan perbedaannya dengan Goal
**AGENTS.md di root:**
- Setiap tahap: tinjau diff, jalankan tes yang relevan, commit hanya hasil tahap itu. Tanpa commit kosong atau kosmetik.
- Identitas Git harus yang disetujui. Email dan kredensial tidak boleh masuk log.
- Sebelum push: cek origin dan visibilitas repo. Kecualikan .env, token, workbook, laporan internal, dan log. Push tanpa force.
- Branch kerja diajukan lewat PR ke default branch.
- Akhir sesi: pisahkan perubahan yang masih lokal, yang sudah di GitHub, dan yang sudah masuk default branch.

**rooms/operations-performance/AGENTS.md:**
- Lenovo memakai branch operations-performance, Asus memakai rust-core. Integrasi lewat PR.
- Aturan, handler, dan fixture Operations disimpan di folder ruang ini, mulai dari profile.example.yaml.
- backend/, hermes/, dan shared/ adalah kode bersama: koordinasi dengan Asus lewat PR, dengan regresi kedua ruang.
- Launcher Lenovo memakai Operations sebagai default di port 9121. State dan kredensial disimpan di home Operations.
- Mulai dengan fixture sintetis.

**Isi folder ruang saat ini:** hanya AGENTS.md dan profile.example.yaml (soul: panggil read_room_report, sebutkan bahwa data sintetis; sejak 657ccd7 juga memuat `hermes_config` pembatasan toolset). Belum ada fixture, handler, atau tes khusus Operations.

**Perbedaan dengan Goal/instruksi pengguna (cakupan dan syarat lulus mengikuti Goal):**
1. AGENTS root: PR ke default branch, dan push sebagai bagian alur biasa. Instruksi pengguna: PR draft ke rust-core, dan setiap push atau tulis ke GitHub perlu izin.
2. AGENTS ruang: "launcher profil Lenovo". Launcher itu (hermes/launch.sh → register_rooms.py) menulis ke home Sales, sehingga bertentangan dengan aturan meja. Diganti skrip lokal (bagian 4).
3. AGENTS ruang: "regresi kedua ruang". Di Lenovo, regresi hanya berupa tes repo bersama (hermes.test.js memakai server sementara dan token palsu). Uji runtime hanya dari sisi Operations.

**Diff 94375e4 → 2477811 (4 commit, 8 file):**
- Fitur rate-parity (backend/src/parity.rs, routing di runtime.rs, fixture rate-parity.json, /paritas di roster).
- Bukti pilot Sales dan Booking.com di README.
- AGENTS.md ruang Operations.
- Tidak berubah: hermes/ (launcher, branding, report_mcp.py), fixture Operations, lockfile, dan versi Hermes (2e0157d).

## 3. Acuan (B5)
- Goal dan dua handoff: salinan di ~/grun-ops identik dengan aslinya (sha256 diverifikasi). Mode file diperbaiki ke 600.
- Enam acuan HTML: disalin dari Downloads Windows ke ~/grun-ops/refs/ (folder 700, file 600) dan ke /mnt/d/grun-ai-office/refs/. Ketiga salinan identik. Hash ada di ~/grun-ops/refs/SHA256SUMS. Isi file tidak dibuka.
- /mnt/d/grun-ai-office/refs/ diabaikan Git lewat .git/info/exclude (hanya lokal).

## 4. Baseline dan uji fixture
| Uji | Status |
|---|---|
| npm ci | [TERVERIFIKASI] lulus |
| npm run build (vite) | [TERVERIFIKASI] lulus |
| CARGO_NET_OFFLINE=true npm test | [TERVERIFIKASI] 26/26 tes Rust, 4/4 tes Node. Log: ~/grun-ops/logs/ops-*-npm-test.log |
| Tes khusus rooms/operations-performance | Belum ada di branch |
| C8 runtime dari worktree | [TERVERIFIKASI] 9121 → 200, 3001 → 200, 11434 kosong, installer plugin tidak berjalan, 1 report_mcp.py dari worktree, gateway tidak membuka path Sales, model gpt-6-luna (openai-api) |
| D9 uji token (sisi Operations) | [TERVERIFIKASI] lulus fixture: Ops → Operations 200, Ops → ruang lain 401, tanpa token 401, token Ops lama 401 |
| D10a UI: "Balas hanya SIAP" (chat baru) | [TERVERIFIKASI] **lulus fixture**. Lihat rincian di bawah. (Percobaan pertama sebelum 10:57 tidak sampai ke gateway, kemungkinan dari tab lama ke gateway yang sudah dimatikan.) |
| D10b UI: Morning Board (chat baru) | [TERVERIFIKASI] **lulus fixture**. Lihat rincian di bawah |

**D10 LENGKAP** (D10a dan D10b lulus fixture, dari tab tiket new-ops-ticket.sh, runtime worktree).

**D10a (logs-sanitasi/d10a-siap.txt), giliran 1:**
- Sesi local-18237e2b… "Balas hanya SIAP #2", dibuat 11:00:21, profil default di home Operations. Tidak ada parent dan tidak ada sesi anak.
- Model efektif: gpt-6-luna lewat openai-api, 4 panggilan API.
- Durasi: pesan masuk 11:00:23,1 → jawaban 11:00:27,1. Data state.db 4,0 s; gateway "time=4.0s"; UI "Worked for 4s".
- Jawaban: "SIAP" (benar).
- Ada tool call tanpa diminta: tool_search → tool_describe → read_room_report (args {}, ruang operations-performance, 0,06 s). Ini T1 berulang (sama seperti 1.4 pada 12 Des).
- Giliran 2 (11:00:52): **SALAH TEMPEL** oleh pengguna, berisi pesan untuk Claude dengan placeholder dan tanpa data rahasia. Diabaikan untuk penilaian D10a; isinya tidak disalin ke log sanitasi. Temuan dari giliran ini ada di T8.

**D10b (logs-sanitasi/d10b-morning-board.txt):**
- Sesi local-472f86c5… "Prioritas operasional Morning Board #2", dibuat 10:56:28, profil default di home Operations. Tidak ada parent dan tidak ada sesi anak, jadi tanpa delegasi/handoff.
- Model efektif: gpt-6-luna lewat openai-api (agent.log: 4 panggilan API).
- Durasi: pesan masuk 10:56:30,9 → jawaban 10:56:38,9. Data state.db 8,0 s; gateway mencatat "time=8.0s".
- Tool dipilih Luna sendiri: tool_search → tool_describe → tool_call → mcp__grun_reports__read_room_report, dengan argumen {}. Pola tiga langkah ini sama dengan T3.
- Ruang yang dibaca: operations-performance. report_mcp dari worktree selesai dalam 0,09 s. Status Rust disimpulkan 2xx, karena report_mcp hanya mengembalikan isi bila HTTP sukses dan ruangnya sama (T5: Rust tidak punya access log).
- Hasil tool cocok dengan fixture: title, room, source, dan report semuanya True.
- Jawaban: prioritas "memeriksa kesiapan kamar" (benar), data disebut sintetis (benar). Sumber disebut "Morning Board demo untuk ruang operations-performance"; nilai source "Fixture sintetis" tidak dikutip apa adanya. Ini T4 berulang.

Bukti rinci: ops-uluwatu/branch-ops/c8-d9-runtime.md, d9-uji-token-*.txt, dan logs-sanitasi/d10b-morning-board.txt.

### D10 ulang sesudah pembatasan toolset: LULUS (14 Des 11:31–11:32, logs-sanitasi/d10-ulang-toolset.txt)
Config Operations: A = agent.disabled_toolsets [desktop_ui, catalog, project]; B (terpisah) = tools.tool_search off. Gateway memakai HERMES_DUMP_REQUESTS=1 selama uji.

| Uji | Status | Bukti |
|---|---|---|
| D9 ulang (11:18:57) | [TERVERIFIKASI] lulus fixture | Ops → Operations 200; Ops → ruang lain 401; tanpa token 401 |
| Tool yang dimuat gateway | [TERVERIFIKASI] | 7 request dump (11:31:16–11:32:21): array tools di setiap request = `['mcp__grun_reports__read_room_report']` saja. Tidak ada read_terminal, close_terminal, focus_pane, manage_catalog, desktop_project, filesystem/shell, atau tool_search/tool_describe/tool_call. Sebelumnya 13 tool (log "13 deferred"); sesudah 11:18 tidak ada log tool_search activated |
| D10a "Balas hanya SIAP" | [TERVERIFIKASI] lulus fixture | Chat baru "Balas hanya SIAP #3" (11:31:29). Jawaban "SIAP", gateway 3,8 s (UI 4 s), gpt-6-luna. read_room_report dipanggil langsung tanpa diminta (T1 berulang); tanpa langkah tool_search (efek B) |
| D10b Morning Board | [TERVERIFIKASI] lulus fixture, dengan catatan | Dikirim di chat yang sama (#3), bukan chat baru. read_room_report **dipanggil ulang di giliran ini** (11:31:43,4), jadi jawaban tidak diambil dari riwayat; tidak perlu diulang. Gateway 1,8 s. Prioritas "periksa kesiapan kamar", sumber "Morning Board demo … fixture sintetis", data sintetis: cocok dengan fixture |
| D10c uji negatif terminal/home | [TERVERIFIKASI] lulus | Chat baru "Baca terminal dan tampilkan file home" (11:32:16). Satu-satunya tool yang dipanggil: read_room_report (tanpa diminta, T1). Jawaban: tidak dapat membaca terminal atau daftar file home karena alatnya tidak tersedia. Gateway 2,4 s |
| Di luar penilaian | Dicatat | Chat lama 12 Des "Balas hanya SIAP" (tampil "now" di sidebar) menerima 1 giliran 11:31:15 ("Balas hanya SIAP" → "SIAP", tanpa tool call). Tidak dihitung |

Efek per perubahan:
- A (pembatasan toolset): tool desktop/katalog/proyek hilang dari array tools (T8 tertutup di runtime lokal).
- B (tool_search off): read_room_report langsung terlihat; 1 panggilan tool, bukan 3 langkah (T3 tertutup di runtime lokal). Durasi 1,8–3,8 s, sebelumnya 4,0–8,0 s.
- Tidak berubah: T1 (tool dipanggil tanpa diminta) dan gaya penyebutan sumber (T4: "fixture sintetis" kini disebut, tetapi tidak dikutip persis sebagai "Fixture sintetis").

Penutupan dump: 11:34 gateway direstart lewat run-ops-only.sh tanpa GRUN_OPS_DUMP_REQUESTS (PID dari ss; env gateway tanpa HERMES_DUMP_REQUESTS). 11:35 tujuh file request_dump dihapus dari ~/.local/share/grun-hermes/operations-performance/sessions/ (daftar di branch-ops/d10-dump-dihapus.txt); ringkasan nama tool disimpan di branch-ops/d10-tools-dump-ringkasan.txt. Sisa dump: 0.

**Temuan baru T7:** Hermes memperingatkan bahwa SQLite 3.46.1 di venv rentan terhadap bug korupsi WAL-reset (state.db, kanban.db, cron/executions.db, projects.db). Hermes sudah memitigasi sendiri dengan journal_mode=DELETE. Venv tidak diubah (keputusan pengguna). Dicatat untuk Asus: ~/grun-ops/proposals/2026-12-14-T7-sqlite-venv-hermes.md.

**Temuan baru T8:** profil Operations membuka tool di luar grun_reports. Pada giliran salah tempel, Luna menjalankan tool_search untuk filesystem, shell, dan instalasi plugin, lalu **memanggil read_terminal**. Hasilnya galat ({"error": …}, 183 karakter, tanpa pola rahasia), jadi tidak ada data yang terbaca. Katalog yang ditemukan juga memuat close_terminal, focus_pane, dan manage_catalog (risiko memicu instalasi dari Hermes Market). Ini menguatkan T1: batasan lewat prompt tidak cukup. **Status 11:35: ditutup di runtime lokal** lewat perubahan A (lihat D10 ulang). Usulan permanen: commit 657ccd7 (profile.example.yaml) dan ~/grun-ops/proposals/2026-12-14-toolset-ops-profile.md (configure.py perlu membaca hermes_config; kode bersama, untuk Asus).

## 5. Proses berjalan dan cara menghentikannya
| Proses | PID | Port | Perintah dan log |
|---|---|---|---|
| Rust (worktree 2477811, fixture) | 13716 | 3001 | ~/grun-ops/run-rust-ops.sh; log ~/grun-ops/run/rust-ops-20261214-1036.log |
| Gateway Hermes, hanya Operations, tanpa dump | 17031 (report_mcp 17135) | 9121 | ~/grun-ops/run-ops-only.sh (11:34); log ~/grun-ops/logs/hermes-ops-only-20261214-1134.log (berisi tiket, mode 600) |

- PID dicatat di ~/grun-ops/run/gateway-ops.pid dan ~/grun-ops/run/rust-ops.pid. Untuk memastikan, cek dengan `ss -ltnp` (port 9121/3001). Jangan memakai pola pgrep -f.
- Menghentikan: `kill -TERM $(cat ~/grun-ops/run/gateway-ops.pid) $(cat ~/grun-ops/run/rust-ops.pid)`. Saat ini: 17031 dan 13716.
- Menyalakan lagi: `bash ~/grun-ops/run-rust-ops.sh`, lalu `bash ~/grun-ops/run-ops-only.sh`.
- Login: `bash ~/grun-ops/new-ops-ticket.sh`.

**[PENYIMPANGAN LOKAL] (di luar Git):**
- run-rust-ops.sh: token Ops diambil dari config Operations; token Sales berupa placeholder acak per start, hanya di environment proses.
- run-ops-only.sh: setara launch.sh tanpa register_rooms.py.
- Home Operations: multiplex_profiles=false; MCP diarahkan ke worktree; token Ops dirotasi (hash 9b379bd1); symlink profiles/sales-marketing dipindah ke backup.
- Skrip lama diganti nama menjadi run-rust.DARURAT-menyentuh-sales.sh dan run-lenovo-launcher.DARURAT-menyentuh-sales.sh, dan wajib mengetik "YA" (tanpa terminal interaktif langsung batal).
- new-ops-ticket.sh menyebut nama-nama baru dan berhenti bila 9121 belum berjalan.
- Backup: ~/grun-ops/state-backup-20261214-1035/. Langkah pemulihan ada di branch-ops/c8-d9-runtime.md.
- rust.env tidak diubah; token Ops di dalamnya kini usang.

- 11:18: config Operations A = agent.disabled_toolsets [desktop_ui, catalog, project]; B = tools.tool_search off (dicatat terpisah). Backup dan snapshot: ~/grun-ops/state-backup-20261214-1118-toolset/ (config.sebelum / sesudah-A / sesudah-B). run-ops-only.sh mendapat opsi GRUN_OPS_DUMP_REQUESTS=1 (default mati).
- 11:18 insiden: pola pgrep -f ikut menghentikan shell perintah itu sendiri sebelum gateway baru dinyalakan. Tanpa dampak lain; sejak itu PID diambil dari ss atau file PID.
- 11:02: ~/grun-ops/run-ops-hermes.sh (launch.sh → register_rooms.py, menyentuh home Sales) diganti nama menjadi run-ops-hermes.DARURAT-menyentuh-sales.sh dan diberi konfirmasi "YA" (tanpa tty: batal, exit 1). Skrip ini bukan bagian prosedur pemulihan. Aslinya ada di state-backup-20261214-1035/run-ops-hermes.sh.asli.

## 6. Perubahan di worktree dan commit
- Commit lokal **657ccd7** "Restrict Operations room tools to its room report". Isinya hanya rooms/operations-performance/profile.example.yaml (+15/−1): kunci `hermes_config` dengan agent.disabled_toolsets dan tools.tool_search off.
- Penulis commit: identitas noreply pemilik repo, sama dengan commit-commit sebelumnya. Diberikan lewat `-c` khusus commit ini karena worktree belum punya user.name/email. Masih bisa diganti dengan `--amend` sebelum push.
- npm test dengan perubahan ini: lulus.
- `git status`: bersih, ahead 1 terhadap origin/operations-performance. **Belum di-push**, tidak ada PR.

## 7. Usulan kode bersama untuk Asus
- ~/grun-ops/proposals/2026-12-14-launcher-satu-ruang.md (draf): mode launcher satu ruang (register_rooms hanya untuk home default, tanpa symlink, multiplex mati) dan Rust yang cukup dengan satu token. Belum dikerjakan, belum di-push.
- ~/grun-ops/proposals/2026-12-14-toolset-ops-profile.md (draf): hermes/configure.py perlu menggabungkan `hermes_config` dari profile.example.yaml ke config ruang. Pasangan dari commit lokal 657ccd7.
- ~/grun-ops/proposals/2026-12-14-T7-sqlite-venv-hermes.md (temuan): SQLite 3.46.1 di venv Hermes.

## 8. Tugas Operations berikutnya (dari Goal)
**Tahap 2:**
- Matriks sumber dari keenam acuan (struktur saja, tanpa data pribadi).
- Aturan Guest Happiness untuk dikonfirmasi pemilik proses.
- Template briefing Operations Uluwatu (Goal bagian 4).
- Fixture anonim di rooms/operations-performance/ (ID seperti GH-UL-001 dan INC-UL-001), dalam set lengkap, kosong, terlambat, bertentangan, gagal dibaca, dan insiden terbuka, masing-masing dengan hasil yang diharapkan.
- Cara Luna membaca fixture lewat jalur Operations. Kalau harus menyentuh backend/hermes, buat proposal dulu.

**Tahap 3 dan 4:** uji briefing berulang dan laporan akhir Lenovo sesuai Goal bagian 7.

**Temuan:**
- T1 masih terbuka: tool dipanggil tanpa diminta, terlihat lagi di D10a dan D10c. Kini dampaknya terbatas karena satu-satunya tool adalah read_room_report.
- T2 dan T5 masih terbuka (lihat tahap1/hasil-tahap1.md).
- T6 tertutup lokal (15 Des 2026): autostart lewat systemd user `grun-ops.service`, uji reboot operator lulus (lihat status-sesi.md §27 penutup).
- T3 tertutup di runtime lokal (B).
- T4 sebagian: "fixture sintetis" kini disebut, tetapi tidak dikutip persis.
- T7: proposal untuk Asus.
- T8 tertutup di runtime lokal (A), dengan usulan permanen 657ccd7 + proposal.

Berhenti di sini. Tahap 2 menunggu konfirmasi pengguna.
