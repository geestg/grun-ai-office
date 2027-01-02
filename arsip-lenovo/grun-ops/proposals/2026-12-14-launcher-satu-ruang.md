# Usulan untuk Asus: launcher satu ruang (draf, belum dikerjakan)
- Kode bersama: hermes/launch.sh, hermes/register_rooms.py.
- Alasan: profil "lenovo" selalu mendaftarkan dua ruang dan menulis ke home ruang lain (config.yaml, .env, profile.yaml),
  plus memasang multiplex_profiles dan symlink. Padahal aturan meja melarang Lenovo menyentuh home Sales.
- Usulan: mode satu ruang (mis. argumen ke-3 "operations-performance-only"/flag --single). register_rooms.py hanya
  mengonfigurasi home default, tidak membuat symlink, dan menulis multiplex_profiles: false. Rust: izinkan satu token
  (ruang tanpa token -> 401/404, bukan 503 untuk semua ruang).
- Dampak ke Sales: perilaku "asus" dan "lenovo" yang ada tidak berubah, karena mode baru bersifat opt-in.
- Rencana uji: test/hermes.test.js ditambah kasus satu token; uji manual Asus 9120 tetap dua ruang; Lenovo 9121 hanya Operations.
- Status: draf. Sementara ini Lenovo memakai skrip lokal (lihat ops-uluwatu/rencana-c7-runtime.md).
