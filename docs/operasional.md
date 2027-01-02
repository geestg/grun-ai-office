# Operasional GRÜN AI Office

Untuk orang yang menjaga aplikasi ini di Asus. Semua perintah dijalankan dari folder repo di WSL. Tidak ada perintah di halaman ini yang mencetak angka bisnis atau kredensial.

## Tiga lingkungan

| | Pengembangan | Preview | Produksi |
| --- | --- | --- | --- |
| Tujuan | Menulis dan menguji kode | Dipakai manager untuk menilai | Layanan perusahaan |
| Tempat | Worktree dan port acak | Asus, `:43102` (briefing resmi) dan `:43112` (Coordinator Workspace) | Belum ada. `:3101` adalah layanan lama dan tidak diubah dari sini |
| Data | Hanya data contoh berlabel | Data perusahaan dengan akses baca | Data perusahaan dengan akses baca |
| Penyimpanan | Folder sementara, dihapus setelah tes | `~/.local/state/grun-ai-office/preview*` | Folder sendiri, tidak dibagi dengan preview |
| Mengganti versi | Bebas | `:43102` tetap `0d98940`. `:43112` lewat `python3 scripts/preview_workspace.py` dari commit di `main` | Lewat langkah [pindah mesin](#pindah-ke-mini-server-atau-cloud) |

Tes menolak berjalan dengan profil nyata: `HOME` dan `TASK_DATA_DIR`-nya selalu sementara. Data contoh hanya aktif bila `GRUN_HERMES_FIXTURE=1`, dan setiap laporannya bertuliskan simulasi.

## Pemeriksaan harian

```bash
python3 scripts/operasi.py
```

Satu baris per bagian: `baik` atau `CEK`. Perintah ini hanya membaca, dan tidak membuka halaman `:43102` karena itu dapat menerbitkan briefing.

| Baris `CEK` | Artinya | Yang dilakukan |
| --- | --- | --- |
| `:3101`, `:43102`, atau `:43112` mati | Prosesnya tidak berjalan | `:43102`: `systemctl --user start grun-preview-43102`. `:43112`: `systemctl --user start grun-preview-43112`. `:3101`: hubungi pemilik layanannya |
| `briefing … gagal` | Jadwal itu tidak menghasilkan versi | `python3 scripts/briefing_job.py --status`, lalu baca alasannya di `journalctl --user -u grun-briefing-preview` |
| `briefing … ditolak` atau `sesi Supabase` | Supabase menolak sesi pembaca. Job berhenti dan tidak mencoba berulang | `python3 scripts/supabase-ro-login.py`, lalu `systemctl --user start grun-briefing-preview` |
| `VHP … dry-run` | Bukan gangguan. Tidak ada request sampai G2 dan G3 dicatat | Lihat [menyalakan VHP](#menyalakan-penarikan-vhp) |
| `VHP …` dengan request sama dengan batasnya | Batas harian tercapai | Tunggu hari berikutnya. Jangan menaikkan batas tanpa persetujuan penyedia |
| `harga Google Hotels` | Harga lebih tua dari tujuh hari | [Izinkan kuotanya](#mengizinkan-harga-google-hotels) (P3) |
| `WSL tetap hidup tanpa terminal` | `.wslconfig` belum berlaku | [Mulai ulang Windows](#memulai-ulang-windows) |
| `ruang penyimpanan` | Kurang dari 5 GB kosong | Kosongkan `target/` lama di worktree yang sudah tidak dipakai |
| `briefing … tidak berjalan` | Laptop atau WSL mati pada jam itu. Sebabnya tertulis di barisnya | Tidak ada. Jadwal terakhir pada hari yang sama menyusul setelah WSL hidup |
| `cadangan` | Belum ada, atau lebih tua dari 48 jam | `python3 scripts/operasi.py --cadangkan` |

Pemeriksaan yang sama berjalan sendiri lima menit setelah WSL hidup dan setiap pukul 13:45 WITA. Hasilnya disimpan di `~/.local/state/grun-ai-office/pemeriksaan`, 60 terakhir.

### Jam yang mundur sebentar

Layanan waktu Ubuntu di WSL dan Windows saling mengoreksi, sehingga jam WSL di Asus mundur sekitar 0,6 detik setiap setengah menit. `timedatectl timesync-status` menampilkannya sebagai `Offset` yang tidak pernah mendekati nol. Kantor tidak terpengaruh: `backend/src/clock.rs` menjaga waktu terbit laporan dan tugas selalu berurutan. Koreksi yang lebih besar dari lima detik tetap diikuti.

Jam Windows dapat diselaraskan dari Settings, Time & language, Date & time, lalu Sync now. Langkah ini tidak memerlukan mulai ulang.

## Jadwal

| Waktu WITA | Unit | Pekerjaan |
| --- | --- | --- |
| 06:20 | `grun-vhp-pull` | Rencana penarikan VHP. Menarik data hanya setelah G2 dan G3 dicatat |
| 08:05, 13:05, 19:05 | `grun-briefing-preview` | Briefing resmi |
| 13:45 | `grun-operasi` | Pemeriksaan, dan cadangan sekali sehari |
| 06:40, belum dipasang | `grun-google-hotels` | Harga Google Hotels. Hanya dapat dipasang setelah kuotanya disetujui (P3) |

Lihat semuanya dengan `systemctl --user list-timers`. Jadwal yang terlewat karena laptop mati dijalankan setelah WSL hidup.

`python3 scripts/briefing_job.py --status` juga menampilkan **asal versi**: dari jadwal mana sebuah versi dibuat, atau dari kantor yang dibuka di browser di luar jadwal.

## Mengizinkan harga Google Hotels

Pilihan kuota dan jumlah pencariannya ada di [permintaan P3](../contracts/data-access-request.md#p3-kuota-google-hotels). `--rencana` menampilkan kebutuhan bulan ini tanpa jaringan dan tanpa memakai kuota.

```bash
python3 scripts/google-hotels-capture.py --rencana
python3 scripts/google-hotels-capture.py --izinkan TANGGAL "RUJUKAN" PENCARIAN_PER_BULAN
python3 scripts/google-hotels-capture.py --pasang
```

- **Batasnya keras:** pencarian berhenti pada angka yang diizinkan, juga bila dijalankan dua kali sehari.
- **Izin kecil:** dibagi rata per hari, mulai dari malam terdekat. Jatah harian yang habis bukan kegagalan.
- **Mencabut:** `--cabut` mengembalikannya ke mode rencana. Harga yang sudah diambil tidak dihapus.

## Memulai ulang Windows

Mulai ulang menghentikan semua layanan, termasuk `:3101`. Jendela yang disarankan: **setelah briefing 13:05 dan sebelum 18:35 WITA**, atau setelah briefing 19:05.

1. Pastikan waktunya aman. Perintah ini menolak bila ada briefing, penarikan, atau tugas agen yang sedang berjalan.
   ```bash
   python3 scripts/operasi.py --siap-mulai-ulang
   python3 scripts/operasi.py --cadangkan
   ```
2. Mulai ulang Windows dari menu Start, lalu masuk seperti biasa.
3. Tunggu dua menit tanpa membuka terminal, lalu buka `http://localhost:43112`. Kantor yang terbuka membuktikan tugas login (O4) dan pemulihan layanan (O2).
4. Buka terminal WSL dan kumpulkan buktinya:
   ```bash
   python3 scripts/operasi.py --setelah-mulai-ulang
   ```
   Perintah ini hanya membaca. Ketiga layanan harus `baik` dengan tepat satu proses masing-masing, dan `WSL dinyalakan tugas login (O4)` harus `baik`. Bila WSL sudah hidup sebelum tugasnya berjalan, barisnya tetap `CEK` karena O4 belum terbukti.
5. Tutup semua terminal WSL, tunggu dua menit, lalu buka lagi `http://localhost:43112`. Kantor yang masih terbuka membuktikan O3.

Membatalkan O3: hapus `%UserProfile%\.wslconfig` (sebelumnya berkas itu tidak ada), lalu mulai ulang Windows.

### WSL hidup sendiri saat login

Terpasang 2 Januari 2027 (**O4**) sebagai tugas `GRUN WSL otomatis`, untuk akun Windows yang dipakai di Asus dan tanpa hak admin. Tugasnya hanya menjalankan `/bin/true` di WSL 20 detik setelah pengguna masuk; unit systemd di dalamnya yang menyalakan layanan. Saat dipicu dengan WSL yang sudah hidup, hasilnya 0 dan tidak ada proses yang bertambah. Menyala sendiri pada login Windows berikutnya belum terbukti.

```powershell
powershell -ExecutionPolicy Bypass -File scripts\wsl-otomatis.ps1 -Distribution <nama dari wsl --list>
powershell -ExecutionPolicy Bypass -File scripts\wsl-otomatis.ps1 -Distribution <nama> -Periksa
Unregister-ScheduledTask -TaskName 'GRUN WSL otomatis' -Confirm:$false    # membatalkan
```

## Cadangan dan pemulihan

```bash
python3 scripts/operasi.py --cadangkan
python3 scripts/operasi.py --uji                                  # cadangan terakhir
python3 scripts/operasi.py --pulihkan <cadangan> <folder baru>
python3 scripts/operasi.py --sandikan                             # salinan tersandi, siap dipindahkan
```

- **Isi:** briefing, laporan, keputusan rekomendasi, jejak akses, tugas agen, agregat VHP, harga Google Hotels, dan rilis yang tercatat. Ada di `~/.local/state/grun-ai-office/cadangan`, 14 terakhir, mode `0600`.
- **Tidak ikut:** kredensial, sesi, PIN, dan kode per orang. Setelah pindah mesin semuanya diisi ulang oleh pemiliknya.
- **Uji:** setiap cadangan dibuka dan dicocokkan per berkas sebelum disimpan. Cadangan yang tidak cocok tidak pernah menggantikan yang lama.
- **Batas:** cadangan berada di laptop yang sama, jadi tidak melindungi dari laptop hilang atau rusak.

### Cadangan di luar laptop

`--sandikan` membuat salinan AES-256 di `cadangan/tersandi`, membukanya kembali, dan mencocokkan isinya sebelum disimpan. Tiga terakhir disimpan. `--uji` dan `--pulihkan` menerima berkas `.gpg` itu. Sudah dijalankan 2 Januari 2027: 276 berkas terbuka dan cocok. Tidak ada yang dikirim ke mana pun sampai tujuannya disetujui (**O5**).

Kuncinya di `~/.config/grun-ai-office/cadangan.kunci`, mode `0600`, dan tidak ikut dicadangkan. **Simpan salinannya di pengelola sandi perusahaan**: tanpa kunci itu cadangan tersandi tidak dapat dibuka.

| Pilihan | Melindungi dari | Yang perlu diputuskan |
| --- | --- | --- |
| Shared Drive perusahaan (disarankan) | Laptop hilang atau rusak, dan dapat dijadwalkan | Folder khusus dan siapa yang boleh membukanya. Google hanya menerima berkas tersandi |
| Drive USB terenkripsi | Laptop rusak, tanpa lewat internet | Siapa yang menyimpan dan kapan dicolokkan. Mudah terlewat |
| Penyimpanan objek, misalnya S3 atau R2 | Sama, dengan versi dan masa simpan | Akun, biaya, dan adminnya. Lebih cocok setelah pindah ke server |

Memulihkan penyimpanan `:43112`, contohnya:

```bash
python3 scripts/operasi.py --pulihkan ~/.local/state/grun-ai-office/cadangan/<nama>.tar.gz ~/pulih
systemctl --user stop grun-preview-43112            # bila dijalankan oleh unitnya
mv ~/.local/state/grun-ai-office/preview-workspace/tasks{,-sebelum-pulih}
cp -a ~/pulih/preview-workspace/tasks ~/.local/state/grun-ai-office/preview-workspace/tasks
systemctl --user start grun-preview-43112
```

Folder lama tetap ada sebagai `tasks-sebelum-pulih` sampai hasilnya diperiksa.

## Menyalakan penarikan VHP

Scheduler sudah terpasang dalam mode rencana. Penarikan baru berjalan setelah dua keputusan dicatat beserta rujukannya:

```bash
python3 scripts/vhp.py --rencana                                   # jumlah request yang akan dipakai
python3 scripts/vhp.py --izinkan G2 <tanggal> <rujukan> <request per hari>
python3 scripts/vhp.py --izinkan G3 <tanggal> <rujukan>
python3 scripts/vhp.py --tahap 1                                   # Uluwatu. 2: Collective. 3: laporan kamar
python3 scripts/vhp.py --cabut                                     # kembali ke rencana saja
```

Naikkan tahap setelah satu pekan tanpa perbedaan rekonsiliasi. Jejak setiap request ada di `vhp/audit.jsonl` tanpa kredensial dan tanpa angka. Penjelasan lengkapnya di [vhp-api.md](../contracts/vhp-api.md#scheduler).

## Mengganti rilis preview

```bash
git fetch origin && git merge --ff-only origin/main
python3 scripts/preview_workspace.py
```

Perintah itu membangun dari commit, menyalakan rilis baru di `:43112`, dan kembali ke rilis lama bila yang baru tidak menjawab. `:43102` tidak dibangun ulang selama masih menjadi acuan briefing resmi.

## Keamanan

| Hal | Aturannya sekarang |
| --- | --- |
| Masuk | Semua `/api/office/*` memerlukan PIN kantor atau [kode per orang](#kode-per-orang). Kode dibandingkan dengan waktu tetap. Setelah 20 PIN salah dari satu alamat, semua PIN ditolak 15 menit |
| Jaringan | Semua layanan hanya mendengarkan di `127.0.0.1` |
| Hak baca | Supabase lewat satu role tanpa hak tulis. VHP hanya empat endpoint laporan. Google Sheets dan Windsor.ai hanya baca |
| Kredensial | `~/.config/grun-ai-office`, mode `0600`, tidak pernah di repo, log, atau chat |
| Data tamu | Hanya agregat. Nama, kontak, dan nomor reservasi ditolak sebelum disimpan |
| Model bahasa | Hasil sumber tertahan dari Luna sampai pemilik data menyetujuinya per sumber |
| Tindakan bisnis | Tidak ada jalur untuk mengubah tarif, promosi, reservasi, CRM, atau mengirim email |

### Kode per orang

Belum dipakai. Sampai ada yang didaftarkan, kantor memakai PIN bersama dan tidak mencatat siapa yang membuka laporan. Siapa saja yang mendapat kode menunggu **O6**.

```bash
python3 scripts/orang.py --tambah "Nama" manager     # atau administrator, pembaca. Kodenya tampil satu kali
python3 scripts/orang.py                             # daftar nama dan peran, tanpa kode
python3 scripts/orang.py --hapus "Nama"
python3 scripts/preview_workspace.py --restart       # supaya perubahannya berlaku
```

| | Administrator | Manager | Pembaca (viewer) | PIN bersama |
| --- | --- | --- | --- | --- |
| Membaca, mengunduh, dan bertanya | Ya | Ya | Ya | Ya |
| Menyetujui, menolak, dan mencatat hasil rekomendasi | Ya, beserta namanya | Ya, beserta namanya | Tidak | Tidak |
| Membaca jejak akses lewat “Jejak akses” di Tanya Koordinator | Ya | Tidak | Tidak | Tidak |

Ketiga peran dan jejaknya sudah diuji dengan nama buatan di server terpisah (`test/people.test.js`). Menambah atau menghapus orang tetap hanya lewat terminal Asus.

- **Jejak akses:** `tasks/akses/<tahun-bulan>.jsonl`, mode `0600`. Isinya waktu, nama, aksi, laporan, dan status, termasuk kode yang salah. Kode, isi pertanyaan, dan angka tidak dicatat.
- **Beri tahu orangnya** bahwa pembukaan laporan dicatat. Lama simpannya belum diputuskan (O6). Tidak ada yang terhapus sendiri.
- **Batas:** kode tersimpan terbaca di `~/.config/grun-ai-office/orang.json` dengan mode `0600`, sama seperti PIN. Untuk server yang dibuka dari jaringan, login perusahaan tetap diperlukan.

## Pindah ke mini server atau cloud

Belum dijalankan. Aplikasinya satu biner Rust dengan satu folder penyimpanan, jadi yang dipindahkan sedikit:

1. Siapkan Linux dengan systemd, pengguna khusus tanpa hak admin, dan jam yang tersinkron. Jadwal memakai zona `Asia/Makassar`, jadi zona mesin tidak berpengaruh.
2. Bangun dari commit di `main`: `npm ci && npm run build` dan `cargo build --release`. Biner dan `dist/` dari commit yang sama.
3. Pulihkan cadangan ke folder baru, lalu arahkan `TASK_DATA_DIR`, `GRUN_VHP_DATA_DIR`, dan `GRUN_GOOGLE_HOTELS_SNAPSHOTS` ke sana.
4. Isi ulang kredensial langsung di mesin itu oleh pemiliknya. Jangan menyalin `~/.config` lewat chat atau email.
5. Pasang unit: satu untuk server, satu untuk briefing, satu untuk VHP, dan satu untuk operasi.
6. Letakkan di belakang HTTPS perusahaan dengan login perusahaan. PIN empat angka yang dipakai bersama hanya cukup untuk preview di laptop, karena mudah ditebak dari jaringan. [Kode per orang](#kode-per-orang) menambah nama dan peran, tetapi tidak menggantikan login perusahaan.
7. Jalankan berdampingan dengan Asus selama satu pekan dan bandingkan briefingnya. Setelah sama, matikan jadwal di Asus supaya sumber tidak dibaca dua kali.

Yang perlu diputuskan sebelum langkah 1: lokasi server, siapa adminnya, cara login, dan tempat cadangan.
