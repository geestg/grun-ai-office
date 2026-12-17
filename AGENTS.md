# Instruksi proyek GRÜN AI Office Visual

Repo ini berdiri sendiri: frontend kantor satu ruang, backend lokal Node (`server/`), fixture sintetis, dan mock Luna. Membangun, menjalankan, dan menguji repo ini tidak boleh memerlukan checkout `geestg/grun-ai-office`, Rust/cargo, runtime di Asus, merge PR di repo inti, atau kredensial. Repo inti hanya acuan baca untuk kontrak dan roster.

## Batas data

- Gunakan fixture sintetis. Jangan menambahkan kredensial, `.env`, token, SQLite, state Hermes, workbook, snapshot Windsor, laporan internal, atau log berisi data perusahaan.
- Frontend hanya membaca laporan melalui `GET /api/office/rooms/{room}/report`. Backend lokal melayani laporan dari `test/fixtures`. Token ruang Hermes tidak boleh masuk ke repo ini atau ke browser.
- Chat memakai mock Luna lokal secara bawaan. Kunci model nyata hanya dari env (`LUNA_API_KEY`) dan tidak pernah di-commit.
- `shared/roster.json` adalah salinan persis dari backend (`main` @ `d6473a6`). Ubah roster di repo backend, salin ke sini, lalu perbarui SHA dan sha256 di `contracts/backend-220b58e.json` (atau snapshot penggantinya).
- `contracts/` mencatat kontrak HTTP backend Rust pada SHA acuan (`220b58e`). Bila backend lokal diubah, perilakunya harus tetap sesuai snapshot. Bila kontrak di repo inti berubah, perbarui snapshot dan catat SHA barunya.
- Port bawaan backend lokal 4310. Di Lenovo jangan memakai 3001 atau 9121 (runtime Ops), dan jangan menyentuh proses runtime Ops.

## Commit, pengujian, dan publikasi GitHub

- Setelah setiap tahap selesai, tinjau diff, lalu jalankan `npm test`, `npm run build`, dan `npm run e2e` (bawaan: backend lokal dan mock Luna). Mode `E2E_BACKEND=rust` dengan `GRUN_CORE_DIR` boleh dipakai sebagai pemeriksaan tambahan, tetapi bukan syarat lulus. Commit hanya perubahan yang termasuk tahap itu, dengan pesan yang menjelaskan hasilnya.
- Gunakan identitas Git yang sudah disetujui, yaitu alamat noreply GitHub pemilik proyek. Jaga email dan kredensial di luar log.
- Sebelum push, verifikasi bahwa `origin` menunjuk ke `datagrun/grun-ai-office-visual`, repo masih privat, dan default branch sesuai. Tinjau file, diff, dan riwayat yang akan dikirim. Push tanpa force-push.
- Jika branch kerja berbeda dari default branch, buat atau perbarui PR dan periksa status merge dari GitHub.
- Catat di PR SHA kontrak dan roster yang dipakai, serta versi Node/npm pengujian. Keputusan lintas repo dicatat di Issue #12 `geestg/grun-ai-office`. Kemandirian Visual dicatat di Issue #2 repo ini.
- Akhiri setiap sesi dengan ringkasan perubahan, hasil tes, SHA commit, branch yang di-push, serta tautan dan status PR. Pisahkan apa yang masih lokal, apa yang sudah ada di GitHub, dan apa yang sudah masuk default branch.
