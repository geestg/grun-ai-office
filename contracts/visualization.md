# Kontrak visualisasi GRÜN AI Office

Berlaku untuk halaman Koordinator, Morning Board, analisis setiap fungsi, serta laporan PDF dan HTML. Kantor tidak menampilkan grafik. Semuanya memakai satu `ChartSpec`.

## Pembagian kerja

| Bagian | Berkas | Tugas |
| --- | --- | --- |
| Kontrak dan validasi | `backend/src/reports/spec.rs` | Bentuk, tujuan, kolom, titik acuan, urutan, pencilan, sumbu, dan teks angka |
| Gambar statis | `backend/src/reports/chart.rs` | Satu gambar vektor yang dipakai HTML dan PDF |
| Grafik penjualan | `backend/src/sales_blocks/charts.rs` | Satu pembangun untuk laporan, briefing, dan analisis Sales & Pick Up |
| Grafik fungsi lain | `backend/src/modules/` | Pricing, Social Media, Guest Analytics, dan Operations |
| Kalender harga 90 malam dan harga setiap penjual | `backend/src/google_hotels.rs`, `PriceNights` dan `PriceCheck` | Satu pembangun untuk Pricing & Yielding dan laporan Harga tampil |
| Ringkasan fungsi dan arsip | `backend/src/reports/glance.rs` | Satu angka dan satu grafik kecil per fungsi, serta jumlah versi per kategori |
| Susunan laporan | `src/report-layout.js` | Grafik utama di samping temuan, lalu semua grafik lain langsung di bawahnya. Tabelnya ada di PDF dan HTML |
| Penyaji browser | `src/chart.js` | Posisi, tooltip, keyboard, pilihan ukuran, dan gerak |

Grafik tidak membawa angka sendiri. Ia menunjuk kolom tabel pada bagian yang sama, jadi grafik dan tabel tidak dapat berbeda. Browser tidak menjumlah, mengurutkan, atau menghitung persentase.

## Isi ChartSpec

| Isi | Kunci di respons | Aturan |
| --- | --- | --- |
| Jenis grafik | `form` | Salah satu bentuk di bawah |
| Metrik dan tujuan | `title`, `purpose` | Wajib. Tujuan ditulis sebagai pertanyaan bisnis |
| Dimensi | `labels`, `grid` | Kolom teks. Dua dimensi hanya untuk heatmap dan kalender |
| Seri dan satuan | `measures[].series`, `measures[].unit` | Seri dalam satu ukuran wajib bersatuan sama. Tidak ada sumbu ganda |
| Titik acuan | `baseline`, `neutral` | Wajib untuk grafik selisih, dan selalu bernama |
| Sumbu bersama | `shared` | Beberapa grafik kecil memakai puncak sumbu yang sama, jadi tingginya dapat dibandingkan |
| Rincian per baris | `details` | Kolom lain dari tabel yang sama, misalnya harga, selisih nominal, dan status setiap penjual. Di layar tampil di samping batangnya; di kalender tampil di tooltip |
| Kelas kalender | `calendar` | Kelas setiap kotak, legend, dan catatannya dihitung backend dari nilai yang belum dibulatkan |
| Urutan | Urutan baris tabel | Bawaannya dari nilai terbesar. Pekan, bulan, dan jumlah kunjungan mempertahankan urutan tabelnya |
| Periode, properti, sumber, status, waktu ambil | `context` | Diambil dari dokumen laporannya |
| Kelengkapan per titik | `partial`, nilai `null` | Lihat bagian Status data |

`ChartSpec::validate` menolak grafik yang melanggar aturan ini sebelum laporan disimpan. Laporan lama yang tersimpan dengan bentuk sebelumnya tetap dapat dibuka.

## Memilih bentuk

| Pertanyaan | Bentuk | Dipakai untuk |
| --- | --- | --- |
| Mana yang terbesar? | `ranking`, batang mendatar terurut dari nol | Pick Up per grup, Channels, Prioritas B2B |
| Naik atau turun dari periode lain? | `grouped`, dua atau tiga periode | MoM dan YoY per kanal, tayangan organik per brand, revenue bulan inap terhadap tahun lalu |
| Seberapa jauh dari acuan? | `diverging`, batang kiri dan kanan dari titik acuan | Perubahan MoM/YoY, Strength of the Day, delta dan gap terhadap standard pace, harga tampil terhadap Situs Resmi |
| Bagaimana bergerak dari hari ke hari? | `line`, satu titik per tanggal | Day by Day, Room Production, tayangan organik, okupansi terhadap standard pace, repeat guest per bulan |
| Tanggal mana yang perlu dilihat, di baris mana? | `calendar`, satu kotak per tanggal dan satu baris per properti atau OTA | Selisih penjual termurah terhadap Situs Resmi untuk 90 malam, dan zona peringkat per Jumat check-in |
| Kombinasi mana yang menonjol? | `heatmap`, dua dimensi kategori | Property × Channel, okupansi menurut properti dan tanggal inap |
| Properti mana yang berbeda polanya? | `line` dengan `shared`, satu grafik kecil per properti | On the books dan standard pace tiga properti |
| Sudah mencapai target? | `bullet`, nilai dan garis target | Fill-up Target setelah kapasitas resmi ada, dan target revenue yang sudah disahkan |

Aturan tambahan:

- Satu tanggal bukan tren. Bagian dengan satu tanggal tidak digambar sebagai garis.
- Angka tunggal ditampilkan sebagai KPI.
- Lebih dari 15 baris dipotong pada grafik dan jumlahnya disebutkan. Tabelnya tetap lengkap. Harga setiap penjual dikecualikan: semua penjual tampil, karena itu yang dicari setelah memilih satu malam.
- Kalender harian memuat sampai 90 tanggal. Di layar sempit ia dipecah menjadi beberapa potongan tanpa menggulir ke samping. Tanggal kosong tetap punya kotak pucat; di PDF dan HTML baris kosongnya tidak ditulis ulang di tabel.
- Kalender sebagai grafik utama memakai lebar penuh, dengan temuan dan rekomendasi di bawahnya.
- Baris jumlah tidak digambar bersama bagian-bagiannya.
- Garis mulai dari nol. Hanya garis selisih dengan acuan bernama di nol yang boleh turun di bawahnya. Yang diberi angka titik terendahnya, bukan puncaknya.
- Pada garis beberapa seri, hanya puncak seri pertama yang ditandai dan diberi angka. Nilai seri lain dibaca dari tooltip atau tabelnya.
- Nama titik acuan ditulis di ruang paling lengang di sepanjang garisnya, di layar maupun di PDF dan HTML.
- Harga tampil Google Hotels disebut Undercut, Parity, atau Website unggul sebagai **status harga tampil**. Kata “paritas terkonfirmasi” hanya untuk tarif yang sudah dicocokkan dengan [booking engine](booking-engine-rates.md#dua-tingkat-validasi).
- Peringkat OTA dan urutan harga penjual tidak pernah digambar dalam satu grafik.

## Bentuk yang belum dipakai

| Bentuk | Yang dibutuhkan lebih dulu |
| --- | --- |
| Bullet Fill-up Target | Jumlah kamar jual resmi per properti. Bentuknya siap dan akan muncul sendiri |
| Strength of the Day per jam | Jam booking. Yang tampil sekarang membandingkan total hari dengan kemarin dan hari yang sama minggu lalu |
| Funnel B2B, WhatsApp, Google Analytics | Tahapan resmi dengan populasi yang sama dan sumber yang aktif |
| Batang 100% sentimen dan histogram skor tamu | Skor atau sentimen per ulasan |
| Tren Meta Ads dan Google Ads | Sumber harian aktif dan definisi konversi yang disetujui |
| Scatter | Dua ukuran dengan cukup pengamatan. Hasilnya tidak boleh disebut sebab-akibat |
| Donut, treemap, Marimekko, Venn, peta, piramida | Pertanyaan bisnis yang tidak lebih jelas dijawab dengan batang terurut |

## Pertanyaan per fungsi

| Fungsi | Grafik utama | Tampil dengan data nyata |
| --- | --- | --- |
| Sales & Pick Up | Day by day, Strength of the Day, kanal, Property × Channel, MoM/YoY | Ya, untuk tanggal dan properti yang terbaca |
| Pricing & Yielding | Pace, gap per pekan, heatmap okupansi, target, kalender harga 90 malam, selisih per penjual | Jumlah kamar per malam, kalender harga, dan harga setiap penjual pada malam yang dipilih. Sisanya menunggu P1 dan P2 di [permintaan akses](data-access-request.md) |
| Social Media | Tayangan, reach, interaksi, engagement rate, dan followers baru per hari, perbandingan periode, konten, pola isi konten | LinkedIn kedua brand. Kanal lain menunggu akses |
| Repeat Guest | Tren bulanan, distribusi kunjungan, sumber, asal tamu | Belum. Menunggu R1 |

Metrik lintas platform tidak pernah dijumlahkan. Setiap baris dan seri menyebut platform dan brand-nya. Forecast hanya digambar bila metode, sumber, dan asumsinya tercatat.

## Grafik kecil di Hasil per fungsi dan Arsip

- Setiap fungsi punya satu angka dan satu grafik kecil, diambil dari tabel laporan yang sudah lolos pemeriksaan. Tidak ada angka baru.
- Grafiknya menjawab pertanyaan utama fungsi itu: garis untuk Sales, selisih untuk Pricing, garis tayangan untuk Social Media. Grafik yang sudah tampil besar di area laporan utama tidak diulang; laporan lain yang masih sepekan menggantikannya.
- Sumbunya milik sendiri dan tanpa angka. Nilainya ada di laporan utama.
- Batang di Arsip menghitung **dokumen**, bukan hasil bisnis, dan judulnya menyebut itu.

## Status data

| Keadaan | Di grafik | Di tooltip dan tabel |
| --- | --- | --- |
| Aktual | Titik atau batang penuh | Angka dan satuan |
| Parsial | Titik kosong dan garis putus-putus | "Masih parsial, nilainya bisa berubah." |
| Belum tersedia | Garis terputus, sel bertanda —, atau teks "belum tersedia". Di bawah grafik disebut banyaknya tanggal yang kosong, atau bahwa garisnya terputus bila hanya sebagian seri yang kosong | "belum tersedia", tidak pernah 0 |
| Nol terverifikasi | Batang nol dengan angka 0 | "Nol tercatat di sumber." |
| Usang | Catatan "Datanya usang." | Waktu ambil tetap tampil |

Pencilan ditandai pada seri harian dengan sedikitnya delapan nilai, memakai batas Tukey (1,5 kali jarak antarkuartil). Tandanya berarti "periksa hari ini", bukan "data salah". Nilainya tidak pernah dibuang.

## Warna

Diuji untuk buta warna, kontras, dan keterangan pada permukaan `#fdfdfb`. Kalender memakai lima kelas dari dua warna acuan, dengan abu-abu di tengah. Setiap kotak Undercut dan Tersembunyi juga bergaris gelap di bawahnya, jadi terbaca tanpa warna.

| Peran | Warna |
| --- | --- |
| Satu seri | `#2c5a47` |
| Beberapa seri, urutan tetap | `#1f7a55`, `#c2851f`, `#3a72c4`, `#d0608f` |
| Di atas acuan, setara, di bawah acuan | `#1f7a55`, `#8d9992`, `#cc7a29` |
| Kalender, dari Undercut 10% atau lebih sampai Website unggul 10% atau lebih | `#9c4a10`, `#d98f4b`, `#d3d9d4`, `#7fb89a`, `#1f6b4a` |
| Heatmap, lima tingkat | `#e7efe8`, `#c5d9ca`, `#9dc0aa`, `#3f7d61`, `#1f5c42` |

Warna tidak pernah menjadi satu-satunya penanda. Selisih juga punya arah dan tanda plus atau minus, seri punya legend, dan heatmap memuat angkanya. Angka setiap kotak kalender ada di tooltip, di pembaca layar, dan di tabel PDF serta HTML. Di atas acuan tidak selalu berarti baik; warnanya hanya menunjukkan arah.

## Interaksi dan gerak

- Tooltip muncul saat elemen ditunjuk, difokus, atau disentuh.
- Setiap grafik punya satu perhentian Tab. Panah, Home, dan End memindahkan titik; Escape menutup tooltip.
- Di kalender harga, klik, Enter, atau pilihan “Malam inap” di baris filter mengganti harga penjual di laporan yang sama. Panah atas dan bawah memindahkan properti. Tidak ada halaman atau panel baru.
- Batang dan garis tumbuh sekali saat pertama terlihat. Data yang sama tidak menggambar ulang apa pun. Data baru menggerakkan batang, garis, dan titik dari nilai lamanya.
- Memilih fungsi memindahkan nama, angka, dan grafik barisnya menjadi kepala area laporan utama. Fokus tetap di baris itu.
- Roda tetikus dihaluskan dengan Lenis di halaman, panel baca, dan percakapan, hanya selama isinya melampaui wadahnya. Keyboard, sentuhan, dan batang gulir memakai gulir bawaan.
- `prefers-reduced-motion` langsung menampilkan keadaan akhir.
- HTML unduhan tetap interaktif tanpa skrip dan tanpa jaringan. PDF memakai ukuran pertama dan menyebut namanya.

## Menambah grafik

1. Tulis pertanyaan bisnisnya, lalu pilih bentuk dari tabel di atas.
2. Pastikan sumber dan definisi metriknya sudah disetujui di [definisi metrik](metric-definitions.md).
3. Tambahkan `ChartSpec` pada bagian yang tabelnya memuat angka itu.
4. Jalankan `cargo test` dan `npm test`. Fixture tampilan harus sama dengan grafik yang dihasilkan backend.
