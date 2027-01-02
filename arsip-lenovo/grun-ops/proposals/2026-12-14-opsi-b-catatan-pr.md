# Catatan PR untuk Asus: Rust membaca fixture Operations dari file (opsi B)

Branch: `ops/rust-fixture-path` (dari `operations-performance`). Diff lengkap: `2026-12-14-opsi-b-hermes.diff`. Status: lokal, belum di-push.

## Mengapa menyentuh `backend/src/hermes.rs` (kode bersama)
Fixture Operations selama ini di-`include_str!` ke biner, jadi setiap skenario uji (lengkap, kosong, terlambat, bertentangan, gagal-dibaca, insiden-terbuka-tanpa-bukti) butuh build ulang. Untuk menilai briefing terhadap `expected/*.json` di Lenovo, Rust perlu membaca file fixture yang ditunjuk env. Perubahan hanya bisa dilakukan di `hermes.rs`, file yang sama dipakai ruang Sales, maka lewat proposal ini.

Perilaku baru (hanya ruang `operations-performance`):
- `GRUN_HERMES_OPERATIONS_FIXTURE_FILE` dibaca hanya bila `GRUN_HERMES_FIXTURE=1`.
- Validasi: ≤32 KiB (dibaca dengan batas), JSON valid, `room == "operations-performance"`, `synthetic == true`. Gagal apa pun → 503.
- Tanpa env, atau fixture mode mati: `include_str!` lama.

## Perubahan yang mengenai jalur Sales
Tidak ada perubahan perilaku. Yang tersentuh secara tekstual:
1. **`authorize()`**: blok pemeriksaan token (panjang ≥32, token Sales ≠ Ops, `ct_eq`, 503/401) dipindahkan apa adanya dari `read()` ke fungsi murni supaya bisa diuji tanpa mengubah env. Urutan pemeriksaan dan kode status sama. `sales_room` diganti `room == "sales-marketing"`.
2. **`MAX_REPORT_BYTES`**: konstanta `32 * 1024` (u64) dipakai bersama oleh validasi fixture Ops dan `ensure!` di `published_report()` Sales. Nilai tetap 32 KiB, perbandingan memakai cast `as u64`.
3. **Cabang di `read()`**: ruang bukan-Sales langsung ke `operations_report()`. Untuk Sales: `GRUN_HERMES_FIXTURE=1` → fixture, selain itu → `published_report` lewat `spawn_blocking`, dengan pemetaan error yang sama (500 / 503).
4. **`test/hermes.test.js`**: starter server diekstrak menjadi `startRust(t, extraEnv)`. Isi tes yang sudah ada tidak berubah, hanya mengambil `base` dan token dari helper. Ditambah satu tes baru untuk Ops.

Tidak diubah: `hermes/report_mcp.py` (dan seluruh `hermes/`), `backend/fixtures/*`, `backend/src/http.rs`, `shared/`, `rooms/`.

## Bukti perilaku Sales tidak berubah
- `git diff` untuk `hermes/`, `backend/fixtures/`, `rooms/`, `shared/`, `backend/src/http.rs` kosong.
- Tes Node yang sudah ada (token silang 401, tanpa token 401, POST 405, MCP `read_room_report` untuk Sales dengan `test/hermes_report_evidence.py`) lulus tanpa perubahan asersi.
- Tes baru memastikan Sales tetap mengembalikan "Tayangan organik demo" saat env fixture Ops diset.
- Unit test `sales_token_cannot_read_operations` mencakup matriks `authorize()` untuk kedua ruang (token benar/silang/tanpa token).
- Tidak ada akses ke token, config, state, atau endpoint Sales selama pengembangan dan uji.

## Hasil tes
- `cargo test --offline --locked hermes`: 9/9 lulus (env tidak diset, file valid, file diabaikan saat fixture mode mati, room salah, >32 KiB, JSON rusak, synthetic bukan true, file hilang, token Sales→Ops 401).
- `CARGO_NET_OFFLINE=true npm test`: semua grup Rust ok, Node 5/5.
- `node --test rooms/operations-performance/fixtures/`: 7/7.
- Uji runtime di Lenovo (D9 + Morning Board) dicatat terpisah di `status-sesi.md`.

## Catatan untuk reviewer
- Env berisi string kosong dianggap "ada" dan menghasilkan 503 (gagal tertutup), bukan jatuh ke fixture bawaan.
- Fixture bawaan (`hermes-operations-report.json`) tidak punya `synthetic`, jadi validasi hanya berlaku untuk file dari env.
