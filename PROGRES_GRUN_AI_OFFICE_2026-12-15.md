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
- **T2: kartu tool MCP tidak terlihat di WebUI (investigasi baca saja, tanpa perubahan kode atau config):**
  - Hermes yang berjalan: checkout 2e0157dd. `display` tidak diset di home Operations, jadi nilai efektif `display.tool_progress` = **`all`** (bawaan tui_gateway).
  - Uji Morning Board (`derived/lengkap`, hash prompt a34e5e87):
    - state.db mencatat `mcp__grun_reports__read_room_report`, isinya sama dengan fixture;
    - klien WebSocket menerima `tool.start` (+4,6 s) dan `tool.complete` (+4,8 s) untuk tool itu.
  - Server tidak bermasalah. Renderer `apps/desktop` melipat semua alat MCP ke baris "Worked for N s" yang tertutup secara bawaan setelah giliran selesai:
    - `lib/tool-render-class.ts:60-71`: MCP tidak ada di `VISIBLE_WHEN_WORK_FOLDED`;
    - `thread/response-group.tsx:234-235`: lipatan tertutup secara bawaan;
    - `tool/fallback.tsx:1495-1499`: baris tool yang terlipat difilter.
  - `tool_progress` hanya menentukan ada atau tidaknya tool feed (`off` menyembunyikan semuanya), bukan apakah kartu MCP tetap terlihat.
  - Bukti tool tetap diambil dari state.db (dan access log Rust setelah T5).

## Asus · Agent 2 paritas harga tampil

Metode pilot berganti ke satu snapshot Google Hotels via SerpApi per properti dan tanggal. Daftar bersponsor dan semua opsi dibaca bersama, dan listing identik dideduplikasi. Pembanding berasal dari label Situs Resmi pada snapshot yang sama. Perbandingan menandai basis harga, mata uang, dan cakupan pajak/biaya, serta menyimpan kondisi tarif yang tersedia. Kesetaraan tarif tetap belum diketahui. Pembanding hilang atau basis yang tidak sebanding menghasilkan harga tanpa status.

Replay sintetis menguji penawaran identik dan penawaran berbeda dari penjual yang sama, pembanding hilang, perbedaan basis dan mata uang, serta batas inklusif ±2%. Rencana harian memuat 90 permintaan untuk tiga properti dan 270 pada Senin. Pengambilan produksi dan penjadwalan belum dijalankan. Hasil koordinasi dicatat di [Issue #8](https://github.com/geestg/grun-ai-office/issues/8).
