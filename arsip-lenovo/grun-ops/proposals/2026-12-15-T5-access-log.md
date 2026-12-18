# Usulan T5: access log Rust opt-in (untuk Laptop 1)

Tanggal: 15 Des 2026 · Dari: Lenovo (Operations & Performance) · Status: **commit lokal, belum di-push, menunggu persetujuan Laptop 1**

- Branch lokal: `ops/rust-access-log` (dari `origin/main` de7c73a), tanpa upstream
- Worktree: `~/src/grun-ai-office-ops-accesslog`
- Commit: **e68e084** "Add an opt-in Rust access log (T5)"
- Runtime Lenovo tidak diganti: Rust 3001 tetap pid 436 (biner dari worktree `operations-performance`), gateway 9121 pid 607.

## 1. Tujuan

T5: Rust tidak punya access log, jadi status HTTP `/api/hermes/rooms/*/report` selama uji hanya bisa disimpulkan dari `report_mcp`. Usulan ini menambah log akses yang **opt-in**, minimal, dan aman, sehingga status dan durasi permintaan bisa dibuktikan langsung dari Rust tanpa mencatat data sensitif.

## 2. Cara mengaktifkan

| Env | Efek |
|---|---|
| (tidak diset), atau nilai selain `1` (`0`, `true`, `yes`, kosong) | Tidak ada log. Router sama persis dengan sebelumnya (layer tidak dipasang). |
| `GRUN_ACCESS_LOG=1` | Satu baris per request ke **stderr**. |
| `GRUN_ACCESS_LOG=1` + `GRUN_ACCESS_LOG_FILE=/path` | Ditambahkan (append) ke file. File dibuat dengan **mode 600**; file lama dipersempit ke 600. Bila file tidak bisa dibuka, Rust berhenti saat start dengan pesan "Access log tidak dapat dibuka" (gagal jelas, tidak diam-diam). |

## 3. Format baris log

```
access time=<RFC3339 UTC, ms> method=<METHOD> path=<path tanpa query> [room=operations-performance] status=<kode> [ms=<durasi>]
```

- Laporan ruang Operations (`/api/hermes/rooms/operations-performance/report`): time, method, path, `room=`, status, `ms=`.
- Laporan ruang lain (Sales atau ruang tak dikenal): **hanya** time, method, path, status. Tanpa `room=` dan tanpa `ms=`.
- Request lain (`/api/config`, `/api/chat`, `/api/a2a/...`, file statis): time, method, path, status, `ms=`.
- Path dan method disanitasi agar tetap satu baris. Hanya karakter URL aman yang dipertahankan, sisanya jadi `?`. Path dipotong 200 karakter dan method 16 karakter, sehingga baris palsu tidak bisa disisipkan lewat `\r\n`.
- Layer dipasang paling luar, jadi status yang dicatat adalah status yang diterima klien (termasuk 403 dari `check_origin`).

Contoh sintetis dari biner hasil build ini (port sementara 3917, token sintetis, file log mode 600):

```
access time=2026-12-15T09:43:01.105Z method=GET path=/api/config status=200 ms=0
access time=2026-12-15T09:43:01.113Z method=GET path=/api/hermes/rooms/operations-performance/report room=operations-performance status=200 ms=0
access time=2026-12-15T09:43:01.119Z method=GET path=/api/hermes/rooms/operations-performance/report room=operations-performance status=401 ms=0
access time=2026-12-15T09:43:01.125Z method=POST path=/api/hermes/rooms/operations-performance/report room=operations-performance status=405 ms=0
access time=2026-12-15T09:43:01.133Z method=GET path=/api/hermes/rooms/sales-marketing/report status=200
access time=2026-12-15T09:43:01.141Z method=GET path=/api/hermes/rooms/unknown/report status=404
```

Request 401 di atas dikirim dengan `Authorization: Bearer BAIT-umpan` dan `?token=BAIT-umpan`. Log memuat 0 kemunculan `BAIT`, `Bearer`, `token`, maupun token sintetis.

## 4. Data yang dilarang (dan cara pencegahannya)

Middleware hanya membaca `request.method()`, `request.uri().path()`, dan `response.status()`. Header dan body tidak pernah dibaca, sehingga yang berikut tidak bisa masuk log:

- header `Authorization`, `X-Access-Code`, `Cookie`, dan token apa pun;
- query string (`uri().path()` tidak memuatnya);
- body request/response dan isi laporan;
- alamat IP klien (tidak dicatat sama sekali, termasuk loopback).

## 5. Dampak ke ruang Sales

- Tanpa env: tidak ada perubahan. `wrap(router, None)` mengembalikan router yang sama.
- Dengan env: respons Sales identik (status, semua header kecuali `date`, dan body), sudah diuji. Baris log Sales hanya berisi time/method/path/status.
- Tidak ada perubahan pada `hermes.rs`, token, fixture, home Sales, endpoint, atau konfigurasi Sales.

## 6. Hasil tes

- `cargo test --all-targets`: lulus. Tes baru di `access_log.rs` 7/7; tes bin 26/26, termasuk tes `hermes.rs` yang sudah ada.
  - Status 200, 401, 404 (ruang tak dikenal dan endpoint tak dikenal), 405, dan 503 menghasilkan baris yang tepat dan berurutan.
  - Nilai umpan di `Authorization`, `X-Access-Code`, `Cookie`, query, dan body tidak muncul di log.
  - Tanpa sink: status, header, dan body identik, dan tidak ada log.
  - Hanya `"1"` yang mengaktifkan log. File log dibuat 600 dan ditambah (append). File yang tidak bisa dibuka menghasilkan error. Ekstraksi `room`, sanitasi, dan batas panjang juga diuji.
- `npm test` (cargo test, build, lalu `node --test`): lulus, Node 6/6. Tes baru *"Access log is opt-in and records no token, query string or body"* menyalakan biner asli:
  - 200, 401 (token umpan), 404, 405, dan Sales 200 dengan `?token=umpan`;
  - 503 dari server dengan token ruang terlalu pendek;
  - 0 kemunculan umpan/token/`Bearer`/isi laporan di stderr;
  - tanpa env dan dengan `GRUN_ACCESS_LOG=0`: 0 baris access, dan respons Sales identik dengan server yang mencatat log.
- `cargo clippy --all-targets`: tidak ada peringatan untuk `access_log.rs`.
- **Uji mutasi** (skrip `mutasi_accesslog.py`; setiap mutan menjalankan cargo test, build, dan tes Node; file dipulihkan dan sha256 dicek): **18/18 mati**, 0 gagal kompilasi.
  - 16 dimatikan cargo test: log aktif tanpa env, env=1 tanpa stderr, file 644, file lama tidak dipersempit, file ditimpa, `wrap` mengabaikan sink, query dicatat, header Authorization dicatat, status konstan, ruang lain mendapat `ms=`, ruang lain mendapat `room=`, Operations tanpa `room=`, room bersarang, tanpa sanitasi, tanpa batas panjang, respons diberi header tambahan.
  - 2 dimatikan tes Node: `http::app` tidak memasang log, dan `main` tidak membaca env.
- Tes Rust tidak mengubah env proses. Logger diuji dengan router stub dan sink buffer; jalur env diuji end-to-end lewat biner di tes Node.

## 7. Diff ringkas

```
 backend/src/access_log.rs | 323 +++++++++ (baru: Sink, from_env, wrap, middleware log, line/room/clean, 7 tes)
 backend/src/http.rs       |   9 +-     (app() menerima Option<Sink>, wrap paling luar)
 backend/src/main.rs       |   4 +-     (mod access_log; Sink::from_env() sebelum bind)
 test/hermes.test.js       |  74 ++++-   (startRust menangkap stderr; tes access log)
```

```diff
-pub fn app(config: Config, runtime: Runtime) -> Router {
+pub fn app(config: Config, runtime: Runtime, access: Option<access_log::Sink>) -> Router {
 ...
-        .with_state(state)
+        .with_state(state);
+    // Outermost, so the logged status is the one the client receives.
+    access_log::wrap(router, access)
```

```diff
+    let access = access_log::Sink::from_env().context("Access log tidak dapat dibuka")?;
 ...
-    let app = http::app(config, runtime);
+    let app = http::app(config, runtime, access);
```

`startRust` di `test/hermes.test.js` kini memakai `stdio: ['ignore', 'ignore', 'pipe']` untuk membaca stderr. Tes lama tidak berubah perilakunya.

## 8. Batasan dan catatan untuk review

- `ms` diukur sampai header respons siap. Untuk SSE (`/api/chat`), durasi streaming tidak ikut dihitung.
- `room=` hanya muncul bila path ditulis persis `operations-performance`. Varian percent-encoded tetap dilayani axum, tetapi dicatat dengan format minimal (lebih sedikit data, bukan lebih banyak).
- Di Windows (non-unix) file dibuka tanpa mode 600, karena Windows tidak punya mode POSIX. Stderr tetap tersedia.
- Path dicatat apa adanya setelah sanitasi. Bila klien keliru menaruh rahasia di path (bukan header/query), rahasia itu ikut tercatat. Endpoint saat ini tidak memakai rahasia di path.
- Penggunaan di Lenovo setelah disetujui: `run-rust-ops.sh` cukup menambah `GRUN_ACCESS_LOG=1`. Stderr sudah masuk log mode 600 di `~/grun-ops/run/`.

## 9. Yang diminta dari Laptop 1

Setuju atau tolak desain di atas, terutama format baris (§3) dan perlakuan ruang non-Operations (§5). Setelah disetujui: push `ops/rust-access-log` dan buka PR ke `main`. Belum ada yang di-push.
