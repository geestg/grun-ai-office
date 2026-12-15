# Ruang kerja Operations & Performance

- Lenovo mengembangkan ruang ini pada branch `operations-performance`. Asus mengembangkan Sales & Marketing pada `rust-core`. Integrasikan branch Operations melalui PR setelah review.
- Letakkan aturan percakapan, handler khusus, dan fixture baru milik Operations pada file tersendiri di direktori ruang ini. Gunakan `profile.example.yaml` sebagai titik awal.
- `backend/`, `hermes/`, dan `shared/` memuat infrastruktur bersama. Koordinasikan perubahan di sana dengan Asus melalui PR dan jalankan regresi kedua ruang. Perubahan di `rooms/sales-marketing/` dikelola dari Asus.
- Gunakan launcher profil Lenovo dengan default Operations di port 9121. Simpan riwayat, state Hermes, dan kredensial di home privat profil Operations di luar Git. Gunakan key dan token ruang Operations sendiri.
- Mulai dengan fixture sintetis. Ikuti `AGENTS.md` di root untuk verifikasi, commit, push, dan review.
