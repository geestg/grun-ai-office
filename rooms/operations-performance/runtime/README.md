# Runtime Operations & Performance: autostart (T6)

File di folder ini hanya untuk ruang Operations. Semuanya tidak mengubah `hermes/launch.sh`, home atau token Sales, maupun kode bersama.

| File | Isi |
|---|---|
| `start-ops.sh` | Peluncur idempoten untuk Rust (fixture sintetis) dan gateway Hermes webapp dengan home Operations |
| `grun-ops.service` | Contoh unit systemd user untuk autostart saat sesi WSL dibuka |
| `uji-terpisah.sh` | Uji pada runtime Operations terpisah (home, port, dan run dir sendiri) |
| `buat-home-uji.py` | Membuat home Hermes uji dari `profile.example.yaml` dengan token acak, tanpa menyalin home live |

## Yang dijamin `start-ops.sh`

- **Hanya profil Operations.** Ruang, port Rust, dan port webapp dibaca dari `config.yaml` home Operations. Skrip berhenti bila salah satu kondisi berikut terjadi:
  - `GRUN_HERMES_ROOM` bukan `operations-performance`;
  - host bukan `127.0.0.1`;
  - webapp mati;
  - home bernama `sales-marketing`;
  - symlink `profiles/sales-marketing` ada di home Operations.

  Token Sales untuk Rust berupa placeholder acak per start.
- **Tidak ada proses ganda.** Kunci `flock` per run dir membuat peluncur kedua menunggu. Kedua port diperiksa sebelum apa pun dijalankan. Keberadaan listener (`ss -ltnH`) diperiksa terpisah dari PID pemiliknya (`ss -ltnpH`):
  - tidak ada listener: komponen dijalankan;
  - listener milik proses Operations yang dikenali: PID dicatat ke PID file;
  - listener milik proses lain, atau listener yang PID pemiliknya tidak terbaca (misalnya milik user lain): skrip keluar dengan kode 1 tanpa menjalankan apa pun.
- **Siap dipakai.** Exit 0 hanya bila:
  - gateway memegang berkas di home Operations;
  - `GET /` webapp = 200 (tunggu sampai ~30 detik karena gateway sempat menjawab 503 saat pemanasan);
  - laporan Rust `operations-performance` dengan token Operations = 200 dan JSON-nya cocok dengan fixture sintetis yang diminta, termasuk saat memakai ulang Rust. Bila berbeda, skrip keluar dengan kode 1. Proses yang sudah berjalan tetap hidup.
- **Rahasia.** Token tidak dicetak dan tidak masuk cmdline (header dikirim lewat stdin). Log, yang berisi tiket masuk webapp, dibuat mode 600 dan tidak dibaca.
- **Fixture.** Rust selalu jalan dengan fixture sintetis (`GRUN_OPS_FIXTURE`, bawaan `derived/lengkap`). Data nyata menunggu keputusan tertulis pemilik proses Operations (Tahap 4).

Baris akhir yang diharapkan:

```
Selesai: rust=<pid> gateway=<pid> HTTP 9121=200 laporan=200 fixture=OPS-UL-FX-LENGKAP profil=operations-performance
```

## Memasang autostart (systemd user, tanpa sudo, tanpa linger)

```bash
cp rooms/operations-performance/runtime/grun-ops.service ~/.config/systemd/user/
# Sesuaikan Environment=GRUN_OPS_WT bila checkout berisi biner Rust ada di tempat lain.
systemctl --user daemon-reload
systemctl --user enable grun-ops.service
systemctl --user start grun-ops.service      # aman meski runtime sudah jalan
```

Syarat: `/etc/wsl.conf` berisi `[boot] systemd=true`. Unit jalan saat sesi WSL user pertama dibuka. Setelah Windows reboot, WSL tidak menyala sendiri, jadi runtime baru jalan saat Ubuntu atau terminal WSL dibuka. Untuk benar-benar tanpa interaksi perlu Task Scheduler Windows, yang berarti mengubah pengaturan Windows dan belum dipasang.

## Status dan log

```bash
systemctl --user status grun-ops.service
journalctl --user -u grun-ops -b -o cat      # hanya baris Rust/Gateway/Selesai; tanpa tiket atau token
ss -ltnp 'sport = :3001' 'sport = :9121'     # bandingkan dengan ~/grun-ops/run/{rust,gateway}-ops.pid
```

## Mematikan autostart

| Cara | Perintah | Efek |
|---|---|---|
| Sementara, tanpa systemctl | `touch ~/grun-ops/NO-AUTOSTART` | Unit dilewati karena `ConditionPathExists`. Hapus file untuk menyalakan lagi |
| Permanen | `systemctl --user disable grun-ops.service` | Tidak jalan di sesi WSL berikutnya |
| Cabut unit | `disable`, lalu `rm ~/.config/systemd/user/grun-ops.service` dan `systemctl --user daemon-reload` | Kembali ke start manual |

Mematikan autostart **tidak** menghentikan runtime yang sedang jalan. Karena `KillMode=process`, `systemctl --user stop grun-ops` juga tidak menghentikannya. Untuk menghentikan runtime, gunakan `kill $(cat ~/grun-ops/run/gateway-ops.pid) $(cat ~/grun-ops/run/rust-ops.pid)` setelah PID dicocokkan dengan `ss`. Jangan pakai `pgrep -f`/`pkill -f`.

## Uji runtime terpisah

```bash
GRUN_OPS_WT=~/src/grun-ai-office-ops \
  rooms/operations-performance/runtime/uji-terpisah.sh /tmp/<dir-baru> [3011] [9131]
```

Uji ini membuat home uji dengan `buat-home-uji.py` dari `profile.example.yaml`, dengan token sintetis acak dan port uji. Tidak ada yang disalin dari home Operations atau Sales live; config live hanya dibaca untuk nomor port. Home uji tidak memuat `.env`, kunci model, atau `state.db`. Uji menolak port yang sama dengan port runtime Operations, hanya menghentikan proses yang memegang home uji atau listen di port uji, lalu menghapus dir uji.

| No | Kasus |
|---|---|
| 1, 1b, 1c | Start dingin lewat unit systemd user sementara. Proses tetap hidup setelah unit oneshot selesai. Gateway memegang home uji, bukan home live |
| 2 | Peluncur dijalankan dua kali lagi: "sudah jalan", PID tetap, satu Rust dan satu gateway |
| 3 | Dua peluncur bersamaan dari keadaan dingin: tepat satu set proses |
| 4 | Port Rust dipakai proses asing: ditolak, proses asing tetap hidup |
| 4b | Port web dipakai proses asing: ditolak sebelum Rust dijalankan |
| 4c, 4d | Listener tanpa PID yang bisa diverifikasi di port Rust/web (stub `ss` di PATH): ditolak, tidak ada yang dijalankan |
| 5 | Config ruang `sales-marketing`: ditolak sebelum ada proses |
| 6 | `NO-AUTOSTART`: unit dilewati |
| 7 | Tidak ada proses uji tersisa |

Cold start pada Asus belum terverifikasi karena bus systemd pengguna tidak tersedia pada sesi uji.
