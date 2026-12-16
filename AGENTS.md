# Instruksi proyek GRÜN AI Office


## Commit, pengujian, dan publikasi GitHub


- Setelah setiap tahap selesai, tinjau diff, jalankan tes yang relevan, dan commit hanya perubahan yang termasuk tahap itu. Gunakan pesan commit yang menjelaskan hasilnya. Jika tonggak operasional berhasil tanpa perubahan kode, tambahkan bukti yang layak disimpan ke catatan proyek yang sudah ada. Hindari commit kosong dan perubahan kosmetik yang hanya menambah jumlah kontribusi.
- Gunakan identitas Git yang sudah disetujui. Pastikan email penulis terhubung dengan akun GitHub pemilik proyek atau memakai alamat noreply GitHub miliknya. Identitas Google Drive tidak menentukan identitas Git. Jaga email dan kredensial di luar log.
- Sebelum push, verifikasi bahwa `origin` menunjuk ke repo GRÜN AI Office yang benar. Periksa visibilitas repo dan default branch aktual. Tinjau file, diff, dan riwayat yang akan dikirim. Kecualikan `.env`, token, workbook, snapshot Windsor, laporan internal, dan log yang berisi data perusahaan. Push commit yang sudah ditinjau ke branch kerja di `origin` tanpa force-push.
- Jika branch kerja berbeda dari default branch, buat atau perbarui PR menuju default branch sesuai alur review repo. Periksa status merge dari GitHub.
- Akhiri setiap sesi dengan ringkasan perubahan, hasil tes, SHA commit, branch yang di-push, serta tautan dan status PR jika ada. Laporkan secara terpisah perubahan yang masih lokal, yang sudah tersedia di GitHub, dan yang sudah masuk default branch.


## Alur koordinasi antar-laptop


- **Pembagian kerja:** Asus menjalankan Sales & Marketing serta Operations & Performance melalui dua profil Hermes terpisah. Lenovo mengembangkan AI Office Visual dua lantai untuk kedua ruang dengan backend Rust dan kontrak data bersama.
- **Pull Request:** setiap laptop mencatat perubahan, hasil tes, dan batasan di PR pekerjaannya.
- **GitHub Issue:** keputusan yang membutuhkan Glen atau pemilik proses dicatat sebagai Issue, misalnya izin memakai data nyata pada Tahap 4.
- **Acuan bersama:** `main` adalah acuan bersama. File progres gabungan diringkas saat milestone tercapai.
- **Saat mulai kerja:** baca `origin/main` serta PR dan Issue yang relevan. Lenovo memulai branch Visual dari SHA fondasi yang sudah lulus uji kedua profil Hermes di Asus dan tercatat di Issue #12.
