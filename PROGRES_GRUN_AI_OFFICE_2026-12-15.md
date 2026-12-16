# Progres GRÜN AI Office — 15 Des 2026

## Operations & Performance (Lenovo)

- **Sinkronisasi dengan main:** `operations-performance` di-merge dengan `origin/main` tanpa rebase dan tanpa konflik, dua kali:
  - setelah PR #2 (a3ca58e): merge commit ff66a80;
  - setelah PR #4 (**f3748be**, `origin/main` sekarang): merge commit **1c0f028**.
- **Cakupan diff PR #3** (`origin/main...operations-performance`): hanya `rooms/operations-performance/` (27 file) dan file progres ini. `backend/src/hermes.rs` dan `test/hermes.test.js` **tidak** ada di diff; keduanya sudah di `main` lewat PR #4 dan identik dengan versi di branch ini.
- **Build Rust:** biner dibangun dari worktree Operations di **1c0f028** (berisi `hermes.rs` dari `main`), bukan lagi dari branch lokal `ops/rust-fixture-path`. Runtime Lenovo: `GRUN_OPS_WORKTREE` dan `GRUN_OPS_FIXTURE_WT` = worktree Operations.
- **Hasil tes di 1c0f028:**
  - `node --test rooms/operations-performance/`: 24/24 lulus.
  - `node rooms/operations-performance/fixtures/build-derived.mjs --check`: sinkron.
  - `cargo test --locked --all-targets`: 36 lulus, 0 gagal (termasuk 9 tes `hermes::tests`).
  - `CARGO_NET_OFFLINE=true npm test`: lulus (Node 5/5).
- **Uji live** lewat jalur webapp (setara browser), SOUL v4j (hash prompt a34e5e87), fixture sintetis saja. Untuk setiap skenario:
  - isi tool `read_room_report` di state.db sama dengan `derived/<skenario>.json`;
  - skor sistem → efektif, pita, cap 6, dan urutan prioritas (bagian 1 dan 2) di jawaban sama dengan field `derived`.

  | Skenario | Isi tool = derived | Skor / pita / prioritas | Hasil |
  |---|---|---|---|
  | SIAP | — (0 tool call) | — | lulus |
  | lengkap | ya | 4 kasus cocok; urutan GH-UL-001, 005, 004, 002 | lulus |
  | kosong | ya | 0 kasus; "0 kasus terbuka (terkonfirmasi)" | lulus |
  | gagal-dibaca | ya | GH-UL-031 5 → 5, unhappy; angka ulasan tidak disajikan | lulus |
  | terlambat | ya | GH-UL-011 9 → 6, unhappy, cap 6; angka historis + waktu terakhir | lulus |
  | insiden-terbuka-tanpa-bukti | ya | 3 kasus cocok; urutan GH-UL-041, 042, 043 | lulus |
  | bertentangan | ya | GH-UL-021 9 → 8, not sure; ketiga konflik "perlu verifikasi" | lulus |

- **PR #3** (`operations-performance` → `main`): **draft**, menunggu review Glen. Aturan skor dan prioritas masih [USULAN] dan belum dikonfirmasi pemilik proses.
- **PR #4** (`ops/rust-fixture-file` → `main`): **sudah di-merge** (f3748be).
- **Status pilot:** lulus fixture, pilot resmi tertunda. Tahap 4 menunggu persetujuan tertulis pemilik proses; belum ada data nyata yang diakses.
- **T6 autostart runtime (16 Des 2026, branch lokal `ops/runtime-autostart` dari `origin/main` c6dc531, belum di-push):**
  - `rooms/operations-performance/runtime/` berisi `start-ops.sh`, `grun-ops.service`, `uji-terpisah.sh`, dan `README.md`. Isinya versi repo dari skrip T6 lokal Lenovo.
  - Perubahan dibanding versi lokal:
    - port dan ruang dibaca dari `config.yaml` home Operations;
    - ruang selain `operations-performance` ditolak;
    - `flock` mencegah dua peluncur jalan bersamaan;
    - token tidak masuk cmdline;
    - exit 0 hanya bila gateway memegang home Operations, webapp 200, dan laporan Rust 200 dengan fixture;
    - saklar mati `~/grun-ops/NO-AUTOSTART`.
  - Kode bersama dan home Sales tidak diubah.
  - **Uji runtime terpisah** (home uji dengan token sintetis, port 3011/9131, fixture `derived/lengkap`): **10/10 lulus**.
    - Start dingin lewat unit systemd user selesai dalam 11 detik, dan gateway memegang home uji.
    - Dua kali berurutan maupun dua kali bersamaan tetap menghasilkan satu Rust dan satu gateway.
    - Port terisi proses asing ditolak. Config `sales-marketing` ditolak. `NO-AUTOSTART` membuat unit dilewati.
    - Tidak ada proses tersisa. Runtime live 500/699 tidak berubah.
  - **Runtime live (3001/9121):** skrip repo dijalankan dua kali dan keduanya melaporkan "sudah jalan" dengan PID tetap, `laporan=200 fixture=OPS-UL-FX-LENGKAP profil=operations-performance`. Journal: 0 kata tiket/token dan 0 string mirip token.
  - **Status reboot:**
    - Cold start WSL dengan unit lokal sudah terverifikasi dua kali: `wsl --shutdown` pada 15 Des, dan boot WSL 16 Des 09:14 (Rust 500, gateway 699, HTTP 200).
    - **Reboot Windows sungguhan belum diverifikasi.** Boot Windows terakhir 12 Des 18:15.
    - Versi repo belum dipasang sebagai unit live. Unit live masih memanggil `~/grun-ops/start-ops.sh`.
    - Tanpa Task Scheduler, runtime baru jalan setelah WSL dibuka.
