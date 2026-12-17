# Instruksi proyek GRÜN AI Office Visual

Repo ini hanya berisi frontend Visual dua lantai. Backend Rust, profil Hermes, roster agen, dan kontrak laporan ada di `geestg/grun-ai-office` (repo inti milik Asus; dari sisi Visual hanya dibaca).

## Batas data

- Gunakan fixture sintetis. Jangan menambahkan kredensial, `.env`, token, SQLite, state Hermes, workbook, snapshot Windsor, laporan internal, atau log berisi data perusahaan.
- Frontend hanya membaca laporan melalui `GET /api/office/rooms/{room}/report` milik backend. Token ruang Hermes tidak boleh masuk ke repo ini atau ke browser.
- `shared/roster.json` adalah salinan persis dari backend. Ubah roster di repo backend, lalu salin ke sini.

## Commit, pengujian, dan publikasi GitHub

- Setelah setiap tahap selesai, tinjau diff, jalankan `npm test`, `npm run build`, dan `npm run e2e` dengan backend pada SHA yang dicatat. Commit hanya perubahan yang termasuk tahap itu, dengan pesan yang menjelaskan hasilnya.
- Gunakan identitas Git yang sudah disetujui, yaitu alamat noreply GitHub pemilik proyek. Jaga email dan kredensial di luar log.
- Sebelum push, verifikasi bahwa `origin` menunjuk ke `datagrun/grun-ai-office-visual`, repo masih privat, dan default branch sesuai. Tinjau file, diff, dan riwayat yang akan dikirim. Push tanpa force-push.
- Jika branch kerja berbeda dari default branch, buat atau perbarui PR dan periksa status merge dari GitHub.
- Catat SHA backend yang dipakai untuk pengujian di PR. Keputusan lintas repo dicatat di Issue #12 `geestg/grun-ai-office` (repo inti milik Asus; Visual hanya membaca dan berkomentar di issue, tanpa push).
- Akhiri setiap sesi dengan ringkasan perubahan, hasil tes, SHA commit, branch yang di-push, serta tautan dan status PR. Pisahkan apa yang masih lokal, apa yang sudah ada di GitHub, dan apa yang sudah masuk default branch.
