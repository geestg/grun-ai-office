GRÜN AI Office Visual: demo mandiri (lokal, Lenovo/WSL)
=======================================================

Sumber: ~/src/grun-ai-office-visual-standalone, branch fix/vite-audit (PR #6, di atas PR #5).
Isi: npm run dev = backend lokal Node (server/) + mock Luna bawaan + Vite.
Data: hanya fixture sintetis (test/fixtures). Chat: mock Luna (balasan tetap). Tanpa repo inti, Rust, atau kredensial.

MEMBUKA
  Browser Windows : http://localhost:33197
  Dari WSL        : http://127.0.0.1:33197
  Halaman meminta kode akses (gerbang kode). Laporan dan chat terbuka setelah kode benar.

KODE AKSES
  ~/grun-ops/visual-demo/access-code.txt (izin 600). Jangan dicetak, dibagikan, atau disalin ke repo.
  Buka berkasnya di editor lokal, salin kodenya, lalu tempel di halaman.
  Kode baru: hapus berkas itu lalu nyalakan ulang. start.sh membuat kode acak baru.

PROSES DAN PORT
  Dijalankan oleh unit systemd user: grun-visual-demo.service
    (~/.config/systemd/user/grun-visual-demo.service → start.sh --foreground → npm run dev)
  Vite              : 33197
  Backend lokal     : 4310 (atau port bebas lain bila 4310 terpakai; tercatat di pids.txt)
  Mock Luna         : port loopback acak, di dalam proses node scripts/dev.mjs
  Log               : ~/grun-ops/visual-demo/dev.log (stdout+stderr unit, ditambahkan)
  JANGAN disentuh   : runtime Ops 3001 (PID 434) dan 9121 (PID 605) / grun-ops.service.

MENYALA OTOMATIS
  Unit di-enable (WantedBy=default.target), After=grun-ops.service (tanpa Requires).
  Menyala saat systemd user manager aktif (WSL aktif dan sesi pengguna dimulai). Linger tidak diaktifkan, tidak ada timer.
  Restart=on-failure (jeda 5 detik).

CEK STATUS
  systemctl --user status grun-visual-demo.service
  systemctl --user is-active grun-visual-demo.service
  ss -ltn | grep -E ':(33197|4310) '

MELIHAT LOG
  tail -f ~/grun-ops/visual-demo/dev.log
  journalctl --user -u grun-visual-demo.service   (event start/stop unit)

MENGHENTIKAN / MENYALAKAN ULANG
  systemctl --user stop grun-visual-demo.service
  systemctl --user start grun-visual-demo.service
  systemctl --user restart grun-visual-demo.service
  Jangan kill manual; jangan pkill/pgrep -f.

MENONAKTIFKAN (tidak menyala otomatis lagi)
  systemctl --user disable --now grun-visual-demo.service
  Mengaktifkan kembali: systemctl --user enable --now grun-visual-demo.service

CARA MANUAL TANPA SYSTEMD (hanya bila unit dinonaktifkan)
  ~/grun-ops/visual-demo/start.sh            (latar belakang, PID ke pids.txt)
  Hentikan: kill $(grep -o '^[a-z-]*=[0-9]*' ~/grun-ops/visual-demo/pids.txt | cut -d= -f2)

MEMPERBARUI KODE
  cd ~/src/grun-ai-office-visual-standalone && git status   (harus bersih; branch fix/vite-audit)
  git pull --ff-only; npm ci bila package-lock.json berubah; lalu systemctl --user restart grun-visual-demo.service.
