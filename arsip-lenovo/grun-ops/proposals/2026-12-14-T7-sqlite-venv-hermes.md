# Temuan untuk Asus: T7, SQLite di venv Hermes (draf; venv TIDAK diubah dari Lenovo)
Dicatat 14 Des 2026, Lenovo (Operations). Status: menunggu keputusan meja Asus (venv Hermes adalah bagian bersama).

## Fakta
- Venv ~/src/hermes-agent/.venv (checkout 2e0157d) memakai Python sistem /usr 3.14.4 yang terhubung ke SQLite 3.46.1.
  python3 sistem juga memakai SQLite 3.46.1 (paket Ubuntu).
- Hermes mencatat sekali per proses per database (sejak 11 Des; terakhir 14 Des 10:36–10:55, home Operations):
  "linked SQLite 3.46.1 ... is vulnerable to the WAL-reset corruption bug (sqlite.org/wal.html#walresetbug) — using
  journal_mode=DELETE instead of enabling WAL. Upgrade to SQLite 3.51.3+ (or backports 3.50.7 / 3.44.6)".
- Database yang terdampak: state.db, kanban.db, cron/executions.db, projects.db.

## Penilaian risiko
- Hermes sudah memitigasi sendiri: WAL tidak diaktifkan dan diganti journal_mode=DELETE. Risiko korupsi akibat bug ini kecil selama mitigasi aktif.
- Efek samping yang mungkin: penulisan lebih lambat dan penguncian lebih ketat. Belum terlihat di uji Lenovo (D10: 4–8 s per giliran, didominasi latensi model).

## Opsi untuk Asus (semua mengubah bagian bersama; jangan dikerjakan dari Lenovo)
1. Biarkan (mitigasi DELETE sudah aktif) dan dokumentasikan di README sebagai syarat lingkungan.
2. Bangun ulang venv dengan interpreter yang membawa SQLite 3.51.3+ (mis. Python terkelola uv), dipatok di README.
   Kedua laptop harus memakai versi yang sama.
3. `hermes update` atau `hermes doctor` sesuai saran Hermes. Ini bertentangan dengan larangan memicu update Hermes,
   jadi hanya boleh atas keputusan bersama, dan branding GRÜN harus diterapkan ulang sesudahnya.

## Rencana uji bila salah satu opsi 2/3 dipilih
- Backup home kedua profil di masing-masing laptop. Uji di Asus dulu: `npm test` dan regresi kedua ruang.
- Lenovo: D9 (uji token sisi Operations) dan D10 (SIAP + Morning Board), lalu cek bahwa peringatan WAL-reset hilang.
