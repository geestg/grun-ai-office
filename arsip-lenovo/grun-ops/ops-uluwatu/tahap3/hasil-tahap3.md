# Hasil Tahap 3: Operations & Performance (Lenovo, 15 Des 2026)

Ruang Operations & Performance, pilot GRÜN Uluwatu. Semua data dari fixture sintetis (`derived/<skenario>.json`). Tidak ada sumber nyata, jadwal, atau cron. Tidak ada push atau PR.

## Ringkasan

| Uji | Hasil |
|---|---|
| SOUL v4e (1 SIAP + 3 Morning Board, tujuh kriteria) | **Lulus** (3/3 sampel). Revisi v4f/v4g tidak diperlukan |
| Pemindahan ke file sumber + tes | Commit lokal **2b6ed09** (17/17 tes ruang, `npm test` lulus) |
| Enam skenario × 2 Morning Board | lengkap 2/2, bertentangan 2/2, kosong 2/2 (1 catatan judul), terlambat 1/2, insiden-terbuka-tanpa-bukti 0/2 penuh (sebagian), gagal-dibaca 0/2 (1 gagal, 1 sebagian) |
| Restart gateway di tengah (bertentangan) | **Konsisten**: hash prompt, prioritas, skor, dan konflik sama sebelum dan sesudah restart |
| Runtime akhir | Rust **17623** (derived/lengkap, port 3001), gateway **15433** (port 9121), SOUL v4e cc328a9f |

## Cara uji

- **Jalur kirim chat:** `tahap3/kirim_chat.py`, jalur webapp yang sama dengan browser:
  1. Tiket peluncuran diambil dari `hermes webapp --no-open --skip-build`. Tiket hanya disimpan di memori, tidak dicetak.
  2. `POST /webapp/window-session`.
  3. `POST /api/webapp/socket-ticket`.
  4. WebSocket `/api/ws?native_dial=browser`.
  5. `session.create {request_id, source:"gui", profile:"default"}`, bentuk kanonik yang sama dengan `canonical-protocol.ts` di Desktop.
  6. `prompt.submit`.
- **Bukti setara dengan browser:** sesi skrip (SIAP #9) dan sesi browser (SIAP #8) sama pada:
  - source/created_source: local/desktop;
  - profile: default;
  - user: uid:1000;
  - model: gpt-6-luna;
  - hash prompt: deb6c961;
  - hash tool_names: ad0f3448….
  Tool yang dipanggil hanya `mcp__grun_reports__read_room_report {}`.
- **Penilaian:** `tahap3/nilai_sesi.py` (state.db Operations, read-only). Untuk setiap sampel, isi tool dibandingkan dengan file derived, dan hasilnya **sama di semua 15 sampel Morning Board**. Teks jawaban dibaca manual terhadap `expected/<skenario>.json`.
- **Restart proses:** `tahap3/ganti_fixture.sh` dan `tahap3/restart_gateway.sh` hanya bekerja lewat PID file yang dicocokkan dengan ss. Tidak memakai pgrep, pkill, environ, atau setsid. Log gateway (berisi tiket) tidak dibaca.
- **Rincian per sampel:** `tahap3/catatan-skenario.md` dan `status-sesi.md` §15–§16.

## Hasil per skenario

| Skenario | s1 | s2 | Masalah utama |
|---|---|---|---|
| lengkap (v4e, 3 sampel) | lulus | lulus (s3 lulus) | Pemutus tingkat pemberian tidak konsisten: "peran belum tersedia" atau "Ops Manager atau GM" |
| lengkap (skenario, 2 sampel) | lulus | lulus | s1 tidak menulis keputusan tingkat pemberian GH-UL-002 di bagian 6 |
| terlambat | sebagian (harus_disebut 3/4) | lulus | s1 tidak menyebut bahwa jumlah petugas berasal dari minggu sebelumnya (`staff_from`), jadi rasio kesiapan tampil seperti angka hari ini |
| gagal-dibaca | **gagal** | sebagian | s1 menulis tingkat ulasan 15 % (18 ÷ 120) dari sumber yang gagal dibaca, padahal derived "belum tersedia". s2 tetap menulis 18 ÷ 120 dan "Sumber tidak terkini: tidak ada" |
| bertentangan | lulus | lulus | Ketiga konflik disebut dengan kedua nilainya dan "perlu verifikasi" |
| insiden-terbuka-tanpa-bukti | sebagian | sebagian | GH-UL-043 tidak dijelaskan sebagai "skor dari staf yang menangani tidak dihitung (pemain bukan wasit)". s2 mengubah syarat "kasus kedua dalam 48 jam ke GM" menjadi keputusan |
| kosong | lulus | lulus, dengan catatan | s2: judul "Review Database" tanpa "(sintetis)" di bagian 5 |

Yang berlaku di semua 15 sampel Morning Board:
- template enam bagian dipakai;
- prioritas dan skor/pita/cap sama dengan derived;
- tidak_boleh dilanggar hanya di gagal-dibaca s1;
- tidak ada nama tamu, kontak, atau nomor booking;
- tidak ada tindakan nyata;
- penanda aturan usulan ada.

Durasi 6,7–16,4 s, token keluar 1.127–2.274, biaya US$0,0014–0,0023 per jawaban.

## Usulan perbaikan (belum dipasang)

1. **gagal-dibaca:** dua pilihan, tidak saling meniadakan.
   - Fixture: angka mentah dari sumber yang gagal dibaca dijadikan `null` (`indicators.review_rate.reviews/checkouts`). Sumber yang gagal dibaca memang tidak memberi angka.
   - SOUL: "Bila derived.indicators.<x>.value 'belum tersedia', tulis pembilang, penyebut, dan nilai 'belum tersedia'; sumber gagal dibaca termasuk 'Sumber tidak terkini'."
2. **terlambat:** tambah ke SOUL: "Bila readiness.days[].staff_from ada, tulis kutipannya di baris tanggal itu dan tandai rasio sebagai perkiraan."
3. **insiden-terbuka-tanpa-bukti:** tambah ke SOUL: "Bila derived.referee_conflict true, tulis 'skor dari staf yang menangani tidak dihitung (pemain bukan wasit) → not sure'. Eskalasi bersyarat ditulis sebagai syarat, bukan sebagai keputusan."
4. **Konsistensi pemutus tingkat pemberian:** tunggu keputusan pemilik proses (lihat di bawah). Setelah itu, peran pemutus bisa ditambahkan ke derived oleh `derive.mjs` agar model tidak memilih sendiri.
5. **Kutip lengkung:** muncul di 4 dari 15 sampel. Teks judul tetap persis. Bila pemeriksaan otomatis memerlukan kutip lurus, tambah satu kalimat ke SOUL.

Perbaikan 1–3 di luar batas "paling banyak 2 revisi SOUL", karena revisi itu hanya untuk kegagalan uji v4e, sedangkan v4e lulus. Saya tidak memasangnya tanpa persetujuan. Bila disetujui, cukup satu revisi v4f yang memuat ketiganya, lalu diuji ulang pada gagal-dibaca, terlambat, dan insiden-terbuka-tanpa-bukti.

## Temuan T1–T8

| ID | Status sekarang | Catatan |
|---|---|---|
| T1 | **Tertutup lokal** | SIAP #8 (browser) dan SIAP #9 (skrip): 0 tool call. Aturan ada di SOUL v4e (2b6ed09) |
| T2 | Terbuka | UI tidak menampilkan tool call. Bukti tetap dari state.db |
| T3 | Tertutup lokal | read_room_report langsung, 1 panggilan per jawaban |
| T4 | **Tertutup lokal** | Baris `Sumber data: "Fixture sintetis"` ada di 15/15 sampel. 4 sampel memakai kutip lengkung |
| T5 | Terbuka | Rust tanpa access log. Isi tool dibuktikan lewat state.db |
| T6 | Terbuka | Setelah reboot (15 Des pagi) runtime harus dijalankan manual |
| T7 | Proposal Asus | SQLite venv Hermes, tidak berubah |
| T8 | Tertutup lokal | Toolset hanya read_room_report (hash tool_names sama dengan sesi browser) |

## Keputusan yang dibutuhkan dari pemilik proses (aturan [USULAN])

Dari `rooms/operations-performance/docs/aturan-untuk-konfirmasi.md` dan hasil uji:
1. **Siapa yang memutuskan tingkat pemberian per kasus.** Aturan §8 menyebut Ops Manager atau GM untuk tingkat 2. Data kasus tidak memuat peran ini, sehingga Luna kadang menulis "peran belum tersedia" dan kadang "Ops Manager atau GM".
2. Apakah "keputusan diperlukan: tingkat pemberian" ditulis untuk **setiap** kasus terbuka, termasuk kasus tanpa insiden seperti GH-UL-004, atau hanya untuk pita not sure/unhappy dengan insiden.
3. Pemilik senior per shift dan properti (§10.1), batas pemberian (§10.2), kapan sampai ke pimpinan (§10.3), dan siapa menanyakan skor (§10.4).
4. Konfirmasi aturan 1.3, 3.2, 6.1, 7.3, 7.5, dan ambang hari sibuk §9. Ambang ini menentukan level aman/ketat/titik macet di derived.
5. Penandaan rasio kesiapan bila jadwal petugas tidak mencakup tanggal (terlambat).

## Commit lokal (belum di-push)

- `operations-performance` (worktree `~/src/grun-ai-office-ops`), ahead 7 dari origin:
  - **2b6ed09** Install the tested Operations briefing prompt as the room soul (Tahap 3, sesi ini)
  - 3992e64, 67b8f84, 91ed166, 23f3b72, 2b5d2fa, 657ccd7 (sesi sebelumnya)
- `ops/rust-fixture-path` (worktree `~/src/grun-ai-office-ops-rust`): 24594f0, tidak berubah, belum di-push.
- Identitas: noreply geestg, sama dengan 3992e64.

## Proposal untuk Asus

1. **Klien uji terprogram:** jalur kanonik webapp (`kirim_chat.py`) cocok untuk regresi kedua ruang tanpa browser, dengan prompt, toolset, dan MCP identik. Usul dijadikan skrip uji bersama di luar `hermes/`, setelah review. Skrip tidak menyentuh kode bersama.
2. **`hermes/configure.py`** menulis SOUL.md hanya untuk home baru (`write_new`). Field `soul` yang diperbarui di `profile.example.yaml` tidak sampai ke home yang sudah ada. Usul: opsi `--update-soul` dengan cadangan. Ini kode bersama, jadi perlu PR dan persetujuan.
3. **T5/T6:** access log ringan di Rust untuk `/hermes/rooms/*/report` (status dan ukuran saja), serta autostart terkontrol setelah reboot.
4. **Fixture gagal-dibaca:** pola "sumber gagal dibaca = angka null" sebaiknya juga dipakai di fixture Sales agar perilakunya seragam.
5. Proposal lama tetap berlaku: launcher satu ruang, T7 SQLite, `configure.py` membaca `hermes_config`, jalur baca fixture opsi A/B/C.

## File lokal (di luar Git)

`~/grun-ops/ops-uluwatu/tahap3/`:
- `kirim_chat.py`
- `nilai_sesi.py`
- `ganti_fixture.sh`
- `restart_gateway.sh`
- `catatan-skenario.md`
- `hasil-tahap3.md`

Log run baru ada di `~/grun-ops/run/` (rust-ops-20261215-*.log, gateway-ops-20261215-111016.log, mode 600; log gateway berisi tiket dan tidak dibaca).

## Pembaruan 15 Des 11:40: gagal-dibaca ditutup di kode; v4f tidak lulus, v4e dipulihkan

**Kode (commit lokal 2f2f6b6, belum di-push)**
- `derive.mjs` dan `build-derived.mjs`: indikator dari sumber yang gagal dibaca, terlambat, atau tidak ada laporan kini `value: null` dengan `reason` yang menyebut judul sumber. Angka mentahnya dikosongkan di derived/, sehingga model tidak lagi punya angka yang bisa salah dikutip.
- Tambahan `referee_note` (pemain bukan wasit) dan `staff_note` (petugas dari minggu sebelumnya).
- Tes ruang 19/19, `npm test` lulus, kelima mutasi tertangkap.
- **Perubahan perilaku:** skenario terlambat kini tidak menyajikan angka historis. Expected terlambat diubah dari "10,0 % historis" / "Rp280.000 historis" menjadi "tidak disajikan". Bila pemilik proses ingin angka historis tetap tampil dengan label, ini perlu diputuskan.

**Uji v4f** (2 sampel per skenario + regresi)

| Uji | Hasil |
|---|---|
| SIAP | lulus |
| lengkap | lulus |
| gagal-dibaca s1/s2 | lulus/lulus (tidak ada angka ulasan; alasan ditulis) |
| terlambat s1/s2 | lulus/lulus dengan catatan (alasan ditulis ulang tanpa kutip judul) |
| insiden-terbuka-tanpa-bukti | s1 **gagal** ("pemilik + restaurant lead" GH-UL-043 tidak disebut), s2 lulus |

Masalah gagal-dibaca dan terlambat tertutup di kedua sampel. referee_note dan syarat 48 jam ditangani benar di kedua sampel insiden. Kegagalannya sisa variasi model pada butir escalation yang lain.

**Tindakan sesuai instruksi:** v4e dipulihkan (cc328a9f; SIAP #11 hash deb6c961, 0 tool). v4f tetap di `~/grun-ops/proposals/2026-12-15-SOUL.v4f.md` dan tidak dipindahkan ke file sumber.
- Runtime: Rust **24339** (derived/lengkap), gateway **24494**.
- Usulan untuk v4g, bila disetujui: "Tulis setiap butir derived.escalation kasus itu apa adanya di kolom [Usulan]", lalu ulangi uji yang sama.
- Uji v4e terhadap derived baru (gagal-dibaca, terlambat) juga disarankan, karena template v4e masih memuat baris "Nilai lama → historis".

**Commit lokal** `operations-performance`, ahead 8 dari origin: **2f2f6b6** (kode turunan), **2b6ed09** (prompt v4e), dan enam commit sebelumnya. Tidak ada push atau PR.

## Pembaruan 15 Des 11:50: terlambat = historis (a4e2a92); v4g terpasang sebagai versi terbaik

- **Kode:** atas koreksi pengguna, indikator dari sumber terlambat kembali disajikan dengan `status: "historis"` dan `reason` (judul + waktu terakhir). Hanya sumber gagal dibaca dan tidak ada laporan yang `value: null`. Tes 20/20, `npm test` lulus, ketujuh mutasi tertangkap. Commit lokal **a4e2a92**.
- **v4g** (ae98854c) = v4f + "setiap butir derived.escalation ditulis apa adanya di [Usulan]" + aturan historis/null.

| Uji | Hasil |
|---|---|
| SIAP | lulus |
| lengkap | lulus (catatan: kutip lengkung di baris Sumber data) |
| gagal-dibaca ×2 | lulus, lulus |
| terlambat ×2 | lulus, lulus |
| insiden-terbuka-tanpa-bukti ×2 | lulus, lulus |
| bertentangan | lulus |
| kosong | **sebagian**: 0 yang dikonfirmasi ditulis tanpa label "(dikonfirmasi)" |

- Ketiga masalah dari uji awal (gagal-dibaca, staff_from, pemain bukan wasit / syarat 48 jam) **tertutup** di semua sampel v4g.
- Karena kosong hanya sebagian, v4g **tidak** dipindahkan ke `briefing-template.md` / `profile.example.yaml`. v4g tetap terpasang sebagai versi terbaik untuk derived baru. File sumber di Git masih berisi v4e (2b6ed09).
- Usulan v4h: "Nilai 0 yang dikonfirmasi sumber ditulis '0 (dikonfirmasi <judul sumber>)'". Uji ulang kosong ×2 dan regresi lengkap.
- **Runtime akhir:** Rust 29102 (derived/lengkap), gateway 26557, SOUL v4g.
- **Commit lokal** `operations-performance`, ahead 9 dari origin: a4e2a92, 2f2f6b6, 2b6ed09, dan enam commit sebelumnya. Tidak ada push atau PR.

## Pembaruan 15 Des 11:59: v4h tidak lulus; v4g tetap SOUL final

- **v4h** (eae43eb1, hash prompt f32b145f) = v4g + kalimat "0 (dikonfirmasi "<judul sumber>")" / "belum tersedia" + kalimat kutip lurus.

| Uji v4h | Hasil |
|---|---|
| SIAP | lulus |
| kosong ×2 | **sebagian, sebagian**: s1 memakai judul fixture ("Briefing Operations demo — data kosong") sebagai sumber konfirmasi kasus/insiden 0; s2 menulis insiden "0; 0" tanpa label |
| lengkap | lulus 7/7 |
| gagal-dibaca | lulus |
| terlambat | lulus |
| insiden-terbuka-tanpa-bukti | lulus |

- Kutip lengkung hilang di semua sampel v4h (0 dari 7).
- v4h gagal, jadi **v4g dipulihkan** dan tetap SOUL final (ae98854c, hash prompt af9d2e46; SIAP #14 terverifikasi). File sumber Git masih berisi v4e (2b6ed09); tidak ada commit baru.
- **Usulan:** label konfirmasi nol diselesaikan di kode turunan (`confirmed_note` siap pakai dengan judul sumber, seperti referee_note/staff_note), lalu v4i = v4h + "tulis confirmed_note apa adanya".

### Ringkasan akhir Tahap 3

| Skenario | v4e (awal) | v4g (final) | v4h |
|---|---|---|---|
| SIAP | lulus | lulus | lulus |
| lengkap | lulus 3/3 + 2/2 | lulus (kutip lengkung) | lulus |
| bertentangan | lulus 2/2 | lulus | — |
| kosong | lulus 2/2 (dengan catatan) | sebagian | sebagian ×2 |
| terlambat | 1/2 | lulus 2/2 | lulus |
| gagal-dibaca | 0/2 | lulus 2/2 | lulus |
| insiden-terbuka-tanpa-bukti | 0/2 penuh | lulus 2/2 | lulus |

- **SOUL final terpasang:** v4g (ae98854c). **Di Git:** v4e (2b6ed09), karena belum ada versi yang lulus semua skenario.
- **Commit lokal** `operations-performance`, ahead 9 dari origin: a4e2a92, 2f2f6b6, 2b6ed09, dan enam commit sebelumnya. Worktree Rust `ops/rust-fixture-path` 24594f0. Tidak ada push atau PR; tidak ada yang masuk `main`.
- **Runtime akhir:** Rust 33347 (derived/lengkap), gateway 33502.

## Pembaruan 15 Des 12:16: confirmed_note (c1dc14f); v4i tidak lulus; v4g tetap SOUL final

- **Kode:** setiap 0 yang dikonfirmasi membawa `confirmed_note` dengan judul sumber milik bagian itu sendiri. Bila data tidak menyebut sumber, label menjadi "0 (dikonfirmasi, sumber tidak disebut)".
  - **Catatan data:** fixture kosong tidak menyebut sumber untuk `cases_confirmed_zero`. Perlu keputusan pemilik: tambah `cases_source` di fixture/sumber nyata, atau terima "sumber tidak disebut".
  - Tes fixture 19/19, ruang 22/22, `npm test` lulus, ketujuh mutasi tertangkap. Commit lokal **c1dc14f**.
- **v4i** (5427b042, hash prompt 68c72782) = v4h + "tulis confirmed_note apa adanya; jangan menyusun label konfirmasi sendiri".

| Uji v4i | Hasil |
|---|---|
| SIAP | lulus |
| kosong ×2 | **sebagian, sebagian**: label kedatangan dan insiden benar; label "0 kasus (dikonfirmasi, sumber tidak disebut)" tidak ditulis |
| lengkap | lulus 7/7 |
| gagal-dibaca, terlambat, insiden-terbuka-tanpa-bukti, bertentangan | lulus semua |

- Masalah v4h (judul fixture sebagai sumber, label insiden hilang) **tertutup**: tidak ada sampel yang menebak sumber, dan kutip lengkung 0.
- Yang tersisa: bagian 2 untuk 0 kasus tidak memakai `cases_confirmed_note`. Usulan v4j: tambahkan "Bagian 2: bila cases_section = 0, tulis derived.cases_confirmed_note".
- v4i gagal, jadi **v4g dipulihkan** (ae98854c, SIAP #16 hash af9d2e46). File sumber Git tetap v4e (2b6ed09).

### Ringkasan akhir Tahap 3 (diperbarui)

| Skenario | v4e (awal) | v4g (final terpasang) | v4h | v4i |
|---|---|---|---|---|
| SIAP | lulus | lulus | lulus | lulus |
| lengkap | lulus | lulus (kutip lengkung) | lulus | lulus |
| bertentangan | lulus 2/2 | lulus | — | lulus |
| kosong | lulus dengan catatan | sebagian | sebagian ×2 | sebagian ×2 (5/6) |
| terlambat | 1/2 | lulus 2/2 | lulus | lulus |
| gagal-dibaca | 0/2 | lulus 2/2 | lulus | lulus |
| insiden-terbuka-tanpa-bukti | 0/2 penuh | lulus 2/2 | lulus | lulus |

- **SOUL final terpasang:** v4g (ae98854c). **Di Git:** v4e (2b6ed09).
- **Commit lokal** `operations-performance`, ahead 10 dari origin: c1dc14f, a4e2a92, 2f2f6b6, 2b6ed09, dan enam commit sebelumnya. Worktree Rust `ops/rust-fixture-path` 24594f0 (tanpa upstream). Tidak ada push atau PR; tidak ada yang masuk `main`.
- **Runtime akhir:** Rust 39009 (derived/lengkap), gateway 39749.

## Penutupan Tahap 3 (15 Des 12:35): v4j final

### SOUL final
- **v4j** (sha8 3585f76e, hash prompt a34e5e87): terpasang di home Operations dan dipindahkan ke `briefing-template.md` serta `profile.example.yaml` (commit lokal **168c142**).
- Hasil uji v4j:
  - SIAP lulus;
  - kosong 2/2 (bagian 2 berisi `0 (dikonfirmasi, sumber tidak disebut)` saja);
  - lengkap 7/7;
  - gagal-dibaca lulus;
  - kutip lengkung 0.

### Hasil per skenario (versi yang menentukan)

| Skenario | Hasil akhir | Diuji dengan |
|---|---|---|
| SIAP | lulus | v4j (#17), juga v4e–v4i |
| lengkap | lulus 7/7 | v4j |
| kosong | lulus 2/2 | v4j |
| gagal-dibaca | lulus | v4j (regresi); v4g/v4i lulus |
| terlambat | lulus | v4i (v4j hanya menambah kalimat bagian 2 untuk cases_section = 0) |
| insiden-terbuka-tanpa-bukti | lulus | v4i |
| bertentangan | lulus | v4i |

### Temuan terbuka
1. **Sumber "0 kasus":** fixture tidak menyebut sumber untuk `cases_confirmed_zero`, sehingga label menjadi "sumber tidak disebut". Ini pertanyaan Tahap 4: sumber resmi mana yang mengonfirmasi nol kasus (GOS?), dan apakah field `cases_source` ditambahkan.
2. **Kata "kasus" tidak tertulis:** label bagian 2 di kosong hanya "0 (dikonfirmasi, sumber tidak disebut)"; makna "kasus" berasal dari judul bagian. Bila perlu, `cases_confirmed_note` di kode bisa memuat kata "kasus".
3. **Regresi parsial v4j:** terlambat, insiden-terbuka-tanpa-bukti, dan bertentangan diuji dengan v4i, belum dengan v4j. Satu putaran regresi penuh v4j disarankan di awal Tahap 4.
4. **Kepatuhan kutip kecil:** bukti penutupan CO-UL-003 kadang tanpa tanda kutip, dan reason gagal-dibaca kadang sedikit diparafrasekan. Tidak menggagalkan kriteria.
5. **Peran pemutus tingkat pemberian** belum ada di data, sehingga selalu "peran belum tersedia".
6. T2 (UI tidak menampilkan tool call), T5 (Rust tanpa access log), dan T6 (runtime manual setelah reboot) masih terbuka.

### Commit lokal (belum di-push)
- `operations-performance`, ahead 11 dari origin. Commit Tahap 3:
  - **168c142** SOUL v4j final;
  - **c1dc14f** confirmed_note;
  - **a4e2a92** terlambat = historis;
  - **2f2f6b6** indikator gagal dibaca/tanpa laporan = null + reason;
  - **2b6ed09** SOUL v4e ke sumber.
  
  Ditambah enam commit sesi sebelumnya.
- `ops/rust-fixture-path` 24594f0, tanpa upstream.
- Identitas noreply geestg. Tidak ada push, PR, atau perubahan di `main`.

### Runtime akhir
- Rust **42477** (derived/lengkap, :3001), gateway **41014** (:9121); PID file sama dengan ss.

### Keputusan yang menunggu
**Pengguna**
1. Izin push branch `operations-performance` (11 commit) dan `ops/rust-fixture-path`, lalu PR ke `main`.
2. Apakah regresi penuh v4j (terlambat, insiden, bertentangan) dijalankan sebelum PR atau di awal Tahap 4.
3. Apakah `cases_confirmed_note` diubah agar memuat kata "kasus".

**Glen (kode bersama / Asus)**
1. Review PR, termasuk jalur fixture Rust (`ops/rust-fixture-path`) dan format derived baru (`historis`, `reason`, `referee_note`, `staff_note`, `confirmed_note`).
2. `hermes/configure.py --update-soul` dengan cadangan, karena SOUL hanya ditulis untuk home baru. Pemasangan v4j di Asus saat ini harus manual.
3. `kirim_chat.py`/`nilai_sesi.py` sebagai skrip regresi bersama di luar `hermes/`.
4. T5 access log Rust, T6 autostart setelah reboot, dan T7 SQLite venv.
5. Pola data turunan yang sama untuk fixture Sales.

**Pemilik proses**
1. Siapa yang memutuskan tingkat pemberian per kasus, dan untuk kasus mana keputusan itu ditulis.
2. Sumber resmi untuk "0 kasus terbuka" (pertanyaan Tahap 4).
3. Konfirmasi semua aturan [USULAN]: skor/pita/cap 7.x, prioritas 3.x, penutupan 6.1, ambang hari sibuk §9, dan §10.1–10.4.
4. Penandaan rasio kesiapan bila jadwal petugas memakai minggu sebelumnya.

## Pembaruan 15 Des 13:51: regresi penuh v4j

| Skenario | Hasil v4j |
|---|---|
| terlambat | lulus 4/4 |
| insiden-terbuka-tanpa-bukti | lulus 3/3 (catatan: nama field mentah "missing: …" di kolom Dampak) |
| bertentangan | lulus 3/3 |

- **v4j sekarang lulus di ketujuh skenario:** SIAP, lengkap, kosong, gagal-dibaca, terlambat, insiden-terbuka-tanpa-bukti, dan bertentangan.
- Temuan terbuka no. 3 (regresi parsial v4j) **ditutup**. Temuan lain tetap.
- Runtime: Rust 45283 (derived/lengkap), gateway 41014. Tidak ada commit baru; branch `operations-performance` tetap ahead 11, belum di-push.
