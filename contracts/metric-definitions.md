# Definisi metrik yang menunggu persetujuan

Status 2 Januari 2027: yang sudah diputuskan hanya dasar Y6, yaitu rumus, tiga kelas, dan dua tingkat validasinya. Sisanya belum disetujui. Kolom “Dipakai sekarang” adalah aturan di aplikasi atau di [rancangan view](sales-production-access.review.sql). Kolom “Saran” adalah usulan tim aplikasi, bukan keputusan.

Pemilik data cukup membalas dengan kode, misalnya “V1 setuju saran” atau “V4 tanpa pajak”. Kode di sini terpisah dari kode [permintaan akses](data-access-request.md), jadi tulis “metrik G3” bila hurufnya sama. Sampai diputuskan, angka yang memakai definisi ini tetap berlabel belum terverifikasi atau tidak ditampilkan.

## Didahulukan

V1, V3, V4, V8, V9, dan K1 perlu dijawab sebelum view dibuat, karena jawabannya mengubah angka booking, revenue, atau target di hampir semua bagian laporan.

## VHP

Pemberi keputusan: pemilik data VHP bersama Revenue.

| Kode | Metrik | Dipakai sekarang | Yang perlu diputuskan | Saran |
| --- | --- | --- | --- | --- |
| V1 | Reservasi yang dihitung di Pick Up | Semua status selain `CANCEL RESERVATION`, tanpa complimentary. `TENTATIVE`, `NO SHOW`, dan `ROOM SHARER` ikut terhitung | Apakah ketiga status itu dihitung? | Keluarkan `TENTATIVE` dan `ROOM SHARER`. `NO SHOW` mengikuti aturan penagihan |
| V2 | Pembatalan | Status terakhir yang dipakai. Booking yang batal hilang dari tanggal booking aslinya, jadi angka hari lampau bisa turun. Jumlah batal tercatat pada tanggal booking, bukan tanggal pembatalan | Apakah angka lampau boleh berubah? | Boleh, dan laporan menyebut waktu pemuatannya. Sumber belum punya tanggal pembatalan |
| V3 | Tanggal booking | `creation_date` dianggap tanggal WITA | Apakah VHP mencatatnya dalam WITA? | Konfirmasi zona waktu ke VHP |
| V4 | Revenue booked dan ADR | `total_revenue` reservasi. ADR = revenue dibagi room nights | Apakah nilai ini memuat pajak, service, dan sarapan? | Tetapkan satu basis untuk semua laporan |
| V5 | Room nights | `nights` × `room_qty`. Jumlah kamar kosong dihitung satu | Apakah pengisian itu benar? | Setuju, bila jumlah kamar memang wajib di VHP |
| V6 | Reservasi termuat ganda | Hanya pemuatan terakhir. View pilot belum melakukannya | Apakah pemuatan terakhir selalu benar? | Setuju |
| V7 | Hari lengkap | Lengkap bila ada pemuatan berhasil pada hari WITA sesudahnya | Apakah booking bisa masuk dengan tanggal mundur? | Setuju, bila tidak ada penundaan lebih dari sehari |
| V8 | Kelompok kanal | Pick Up: Direct termasuk Event, B2B, dan OTA termasuk “Other”. Channels: Direct, Event, OTA, serta Agen & wholesale yang memuat “Other” | Pakai satu atau dua pengelompokan? “Other” masuk ke mana? | Satu pengelompokan, dengan “Other” terpisah |
| V9 | Pembanding tahun lalu | Channels memakai 52 minggu sebelumnya. Sales by Channels memakai tanggal yang sama | Mana yang resmi? | 52 minggu untuk harian dan mingguan, tanggal yang sama untuk bulan berjalan |
| V10 | On the Books | Status `GUARANTEED`, `IN HOUSE`, dan `CHECK OUT`, termasuk complimentary | Apakah complimentary dihitung sebagai kamar terisi? | Setuju, karena kamarnya memang terpakai |
| V11 | Room Production | Status `IN HOUSE` dan `CHECK OUT`. Revenue dibagi rata ke setiap malam. Complimentary ikut di jumlah kamar dan juga ditampilkan terpisah | Apakah sama dengan laporan Room Production di VHP? | Cocokkan satu malam sebelum dipakai |

### Tambahan dari dokumen VHP Direct API

Dibaca dari dokumen V1.0.1 dan [respons nyata 31 Desember 2026](vhp-api.md). Tidak satu pun mengubah aturan di atas.

| Kode | Yang ditemukan | Dampak |
| --- | --- | --- |
| V1 | Status berupa kode: 3 Tentative, 9 Cancel Reservation, 10 No Show, 11 dan 13 Room Sharer, 12 Add Bill, 99 Deleted. Kode 2, 4, dan 5 juga ada | Konektor memakai aturan yang sama dengan Supabase, dan menyimpan jumlah per status supaya pilihan lain dapat dihitung. Kode 99 tidak dihitung |
| V2 | Ada `modified-date` tanpa jam. Tanggal pembatalan tidak ada | Pembatalan hanya terlihat pada tarikan ulang. Respons nyata sama dengan dokumen |
| V3 | Zona waktu `creation-date` tidak ditulis. Pembagian per harinya sama dengan `creation_date` di Supabase | Masih perlu konfirmasi |
| V4 | `total-revenue` disebut “actual total revenue”, `expected-revenue` disebut “estimated revenue”. Mata uang dan pajak tidak ditulis. `room_rate` memuat pajak dan service 21% pada satu malam Collective yang diperiksa | Untuk booking yang belum menginap, perlu dipastikan kolom mana yang berarti revenue booked |
| V11 | `inhouseGuestList` mengirim kamar per malam, yang cocok dengan Supabase, dan `lodging` yang nett | Jumlah kamar sudah ditampilkan. Revenue menunggu keputusan: nett (`lodging`) atau termasuk pajak dan service |
| K2 | `historyOOO` mengirim baris `ACTIVE` dan `HISTORY`. Kode `ind` 1, 2, dan 3 muncul tanpa arti yang tertulis | Belum dapat mengurangi kapasitas |

## Kapasitas

Pemberi keputusan: pemilik operasional properti.

| Kode | Metrik | Dipakai sekarang | Yang perlu diputuskan | Saran |
| --- | --- | --- | --- | --- |
| K1 | Jumlah kamar jual | Kosong. Acuan berbeda: Uluwatu 67, 66, atau 65, Canggu 15 atau 16, Ubud 3 | Angka resmi dan tanggal berlakunya | Satu angka per properti |
| K2 | Kamar rusak | Belum dikurangkan | Apakah kamar rusak jangka panjang mengurangi kapasitas? | Kurangi bila tidak dijual selama sebulan atau lebih |
| K3 | Fill-up Target | 80% kamar jual, diukur terhadap room nights yang terjual per hari booking | Apakah 80% berlaku untuk semua properti dan musim? | Tetapkan per properti |

## Pricing & Yielding

Pemberi keputusan: Revenue. Aturan awal Y1–Y5 mengikuti Pricing Cockpit, dan Y7–Y9 mengikuti Brief AI Office. Semuanya belum tampil dengan data nyata. Y6 mengikuti Brief dan sudah tampil sebagai pemantauan harga publik.

| Kode | Metrik | Dipakai sekarang | Yang perlu diputuskan | Saran |
| --- | --- | --- | --- | --- |
| Y1 | Okupansi on the books | Kamar terjual per malam inap dibagi kamar jual. Status sama dengan V10 | Apakah kamar rusak sementara dihitung tidak tersedia? Acuan tidak menghitungnya mulai H-30 | Ikuti K1 dan K2, satu aturan untuk semua rentang |
| Y2 | Standard pace | Rata-rata okupansi pada jarak hari yang sama sebelum menginap, dari malam 2025 di bulan inap yang sama. Ini aturan Pricing Cockpit. Brief memakai pembanding lain, yaitu on the books tahun lalu pada jarak hari yang sama (STLY), dan itu belum dihitung | Cukup memakai standard pace, atau STLY ditampilkan juga? Di Ubud, satu bulan hanya tiga kamar | Standard pace untuk awal. STLY ditambahkan bersama P1 bila diminta |
| Y3 | Delta dan gap | Delta = okupansi on the books − pace. Gap room nights = jumlah delta × kamar jual. Gap revenue = gap × ADR yang sudah terjual pada pekan yang sama | Apakah ADR pekan itu dasar yang tepat? | Setuju, dan sebut sebagai perkiraan |
| Y4 | Pace change | Gap sekarang dikurangi gap 7 hari lalu. Booking yang batal dalam 7 hari itu tidak terlihat. Pricing Cockpit membandingkan dengan sesi pembaruan sebelumnya, yang jaraknya berubah-ubah | Apakah 7 hari tetap boleh menggantikan “sesi sebelumnya”? | Setuju, supaya jaraknya selalu sama |
| Y5 | Forecast dan target | Forecast = revenue on the books dibagi pace, dari Pricing Cockpit. Brief memakai cara lain: on the books ditambah rata-rata pickup historis dari jarak hari yang sama (aditif). Keduanya persyaratan perusahaan dan hasilnya dapat berbeda jauh bila pace masih kecil. Tidak tampil sampai salah satunya disahkan. Target hanya yang berstatus disahkan | Metode mana yang resmi, target bulanan, dan pemiliknya | Sahkan target dulu. Untuk forecast, metode aditif Brief lebih tahan pada malam yang masih jauh |
| Y6 | Selisih harga | Nominal = harga OTA − Situs Resmi. Persen = nominal ÷ Situs Resmi × 100. Undercut di bawah −2%, Parity −2% sampai +2%, Website unggul di atas +2%, dihitung sebelum pembulatan. Dari satu pengambilan Google Hotels untuk 1 kamar, 2 dewasa, 1 malam, IDR, pasar Indonesia, termasuk pajak dan biaya. Kalender memakai penjual termurah setiap malam. Malam tanpa harga resmi yang sebanding dibiarkan kosong | **Diputuskan Glen 2 Januari 2027** mengikuti Brief: harga tampil dipantau tanpa menunggu booking engine, dan hanya disebut paritas terkonfirmasi setelah [tingkat B](booking-engine-rates.md#dua-tingkat-validasi). Yang tersisa: kuota (P3) | — |
| Y7 | RevPAR | Revenue on the books dibagi seluruh kamar jual, terisi atau tidak | Dasar revenue sama dengan V4, dan kamar jual sama dengan K1 dan K2? | Setuju |
| Y8 | Pickup yang dibutuhkan | (Target − revenue on the books) ÷ ADR bulan itu ÷ hari tersisa, dibandingkan dengan rata-rata pickup 14 hari terakhir. Sampai 1,0 kali on track, sampai 1,3 kali berisiko | Apakah 14 hari mewakili laju normal, dan batasnya tepat? | Setuju, mengikuti Brief AI Office |
| Y9 | Dorong, tahan, naikkan | Dorong bila okupansi 10 poin atau lebih di bawah standard pace, naikkan bila 10 poin atau lebih di atasnya, selain itu tahan. Untuk 30 malam terdekat | Berapa poin batasnya, dan apakah berbeda per properti? Di Ubud satu kamar sudah beberapa poin | Tetapkan per properti |
| Y10 | Booking baru per bulan inap | Room nights booking yang dibuat dalam 1, 7, dan 14 hari lengkap terakhir, dibagi menurut malam inapnya. Pembatalan booking lama tidak mengurangi | Apakah perlu dikurangi pembatalan? | Tampilkan seperti ini sampai tanggal pembatalan tersedia |
| Y11 | Posisi harga terhadap pembanding | Harga tampil kita ÷ median hotel pembanding − 1, per malam inap. Median perlu sedikitnya tiga hotel yang masih menampilkan harga | Hotel mana saja, empat sampai enam per properti (P5)? | Hotel sejenis di area yang sama, ditinjau tiap kuartal |
| Y12 | Malam ramai di pasar | Sedikitnya separuh pembanding habis terjual, atau menaikkan harga 10% atau lebih sejak pembacaan sebelumnya | Apakah 50% dan 10% sesuai? | Setuju untuk awal |

Pembanding tahun lalu memakai tanggal yang sama (V9). Rentang analisisnya 30, 90, dan 120 malam mulai malam ini.

## Peringkat OTA

Pemberi keputusan: pengelola OTA. Aturannya dari Brief AI Office, dan berlaku setelah sumbernya disetujui (P6). Peringkat adalah posisi kita di hasil pencarian satu OTA. Urutan penjual di Google Hotels tidak pernah dipakai sebagai peringkat.

| Kode | Metrik | Dipakai sekarang | Yang perlu diputuskan | Saran |
| --- | --- | --- | --- | --- |
| N1 | Posisi | Median posisi dari pencarian yang menampilkan properti kita: destinasi Uluwatu, Canggu, atau Ubud, dua dewasa, dua malam, check-in Jumat, IDR, pasar Indonesia, tanpa login, dengan urutan bawaan OTA yang dicatat. Pencarian dengan parameter lain ditolak. Dibaca untuk 12 Jumat setiap hari dan 52 Jumat setiap Senin; perubahan hanya dihitung dari Jumat yang ada di kedua pembacaan | Setuju? | Setuju |
| N2 | Zona | 1–15 layar pertama, ditulis “x dari 48” untuk 12 Jumat di empat OTA. 16–60 lewat filter, 61 ke bawah | Apakah batasnya sama untuk keempat OTA? | Setuju untuk awal |
| N3 | Tersembunyi | Dapat dibooking, tetapi tidak ada di 400 hasil teratas. Dihitung terpisah, tidak ikut median | Setuju? | Setuju |
| N4 | Diskon dan posisi | Korelasi peringkat per OTA, sedikitnya delapan pencarian. Tidak disebut sebab-akibat | Setuju? | Setuju |

## Repeat Guest

Pemberi keputusan: pemilik data tamu. Aturannya mengikuti acuan “Tamu repeater Grün Uluwatu”, dan hanya agregat yang boleh sampai ke aplikasi.

| Kode | Metrik | Dipakai sekarang | Yang perlu diputuskan | Saran |
| --- | --- | --- | --- | --- |
| T1 | Inap yang dihitung | Reservasi berbayar di Uluwatu yang tamunya sudah datang sejak 1 Januari 2024 | Apakah properti lain dan complimentary ikut? | Mulai dari Uluwatu berbayar |
| T2 | Tamu teridentifikasi | Email atau sembilan angka terakhir telepon yang sama berarti tamu yang sama. Email relay OTA tidak dipakai | Setuju? | Setuju |
| T3 | Kunci bersama | Email atau telepon dengan lebih dari tiga nama atau lebih dari 50 tanggal datang dianggap milik agen | Apakah batasnya tepat? | Setuju, lalu periksa contohnya di database |
| T4 | Satu kunjungan | Inap bersambung atau berjeda paling lama satu hari | Setuju? | Setuju |
| T5 | Repeat guest | Sedikitnya dua kunjungan. Selalu disebut batas minimum selama ada inap tanpa identitas. Kelompok di bawah lima tamu digabung atau disembunyikan | Apakah batas lima cukup? | Setuju |
| T6 | Lead time dan lama inap | Lead time = median hari dari tanggal booking sampai tanggal datang. Lama inap = rata-rata malam per kunjungan. Kunjungan pertama setiap tamu masuk “tamu baru”, sisanya “tamu kembali” | Setuju? | Setuju |
| T7 | Properti yang dikunjungi kembali | Tamu Uluwatu yang datang lagi ke Uluwatu, dan tamu Uluwatu yang juga menginap di Canggu atau Ubud menurut email atau telepon yang sama | Apakah identitas boleh dicocokkan antarproperti? | Setuju, selama yang keluar hanya jumlah |

## Live dan per jam

Pemberi keputusan: Revenue. Bagian ini juga menunggu jam booking dari VHP.

| Kode | Metrik | Dipakai sekarang | Yang perlu diputuskan | Saran |
| --- | --- | --- | --- | --- |
| L1 | Live Now | Hari ini dibanding kemarin dan hari yang sama minggu lalu, pada jam yang sama | Apakah kedua pembanding cukup? | Setuju |
| L2 | Strength of the Day | Kuat bila sedikitnya 10% di atas rata-rata kedua pembanding, lemah bila lebih dari 10% di bawahnya | Batas 10% dan jumlah booking minimum | Tambahkan jumlah minimum, karena properti kecil mudah melewati 10% |
| L3 | Hari biasa | Rata-rata hari yang sama pada empat minggu terakhir, pada jam yang sama | Apakah hari libur dikeluarkan? | Ya, setelah kalender liburnya ada |

## WhatsApp

Pemberi keputusan: pemilik data WhatsApp.

| Kode | Metrik | Dipakai sekarang | Yang perlu diputuskan | Saran |
| --- | --- | --- | --- | --- |
| W1 | Chat tamu | Kontak bertanda tamu, selain percakapan internal dan keluhan, menurut waktu pesan pertama | Apakah tamu lama yang menghubungi lagi dihitung baru? | Hitung percakapan baru saja |
| W2 | Permintaan kamar | Percakapan bertipe `room_reservation`, hasil penandaan otomatis | Apakah ketepatan penandaan sudah cukup? | Periksa contoh sebelum dipakai |
| W3 | Permintaan terkonfirmasi | Tahap `confirmed`, `booked`, atau `post_stay`, atau status `confirmed` | Apakah semuanya berarti booking terjadi? | Sebut “terkonfirmasi di chat” dan jangan jumlahkan dengan booking VHP |
| W4 | Tanggal yang dikecualikan | 28 November–5 Desember 2026 tidak dipakai sebagai pembanding, karena penandaan mati | Apakah rentangnya tepat? | Setuju |

## Social Media organik

Pemberi keputusan: Marketing.

| Kode | Metrik | Dipakai sekarang | Yang perlu diputuskan | Saran |
| --- | --- | --- | --- | --- |
| M1 | Tayangan, reach, dan engagement | Definisi platformnya sendiri. Tidak dijumlahkan lintas platform, dan reach harian tidak dijumlahkan menjadi reach periode | Setuju? | Setuju |
| M2 | Engagement rate | Seluruh engagement periode dibagi seluruh tayangannya, pada platform yang sama. Bukan rata-rata persentase harian, karena hari yang sepi akan berbobot sama dengan hari yang ramai. Tren hariannya memakai tanggal yang sama; hari tanpa tayangan dibiarkan kosong | Pembaginya tayangan atau reach? | Tayangan untuk LinkedIn, lalu tetapkan per platform |
| M3 | Periode | 7 atau 30 hari UTC yang sudah selesai, dibanding periode sepanjang itu tepat sebelumnya | Cukup? | Setuju |
| M4 | Pertumbuhan followers | Followers baru organik, tanpa yang datang dari iklan. LinkedIn mengirimnya terlambat sekitar satu hari | Ditampilkan sampai hari terakhir yang tersedia? | Setuju, dengan tanggalnya |
| M5 | Skor dan grade konten | Interaksi berbobot dibagi median 90 hari untuk akun dan format yang sama. LinkedIn: suka 1, komentar 2, bagikan 3, klik 2. Instagram, Facebook, dan TikTok: simpan 3 menggantikan klik. Pinterest: klik pin 1, simpan 3, klik ke situs 4. Strong mulai 2,0, Good 1,3, OK 1,0, Below 0,8. Dinilai setelah 7 hari, dan hanya format dengan sedikitnya 5 konten | Apakah bobot, batas umur, dan jumlah minimumnya tepat? | Setuju, mengikuti Brief AI Office |
| M6 | Pola isi konten | Median skor M5 dari konten dengan tanda yang sama dalam 90 hari, sedikitnya lima konten. Menang bila 1,3 ke atas. Terbukti bila menang di lebih dari satu dari tujuh brand atau lebih dari satu bulan; selain itu dugaan. Konten kolaborasi tidak ikut. Tandanya dari [daftar tetap](content-tags-v1.schema.json) | Siapa yang memberi tanda: Marketing, atau model setelah pengiriman gambarnya disetujui? | Mulai dari Marketing untuk konten baru |

## Google Analytics dan iklan

Pemberi keputusan: Marketing.

| Kode | Metrik | Dipakai sekarang | Yang perlu diputuskan | Saran |
| --- | --- | --- | --- | --- |
| G1 | Sesi berbayar | Medium iklan, serta kanal Paid, Cross-network, dan Display. Semua sisanya disebut organik | Apakah direct, referral, dan email boleh disebut organik? | Ganti namanya menjadi “tidak berbayar” |
| G2 | Revenue website | Angka Google Analytics tanpa konversi | Mata uangnya apa? | Tampilkan setelah mata uang dipastikan |
| G3 | Transaksi website | Transaksi Google Analytics | Apakah boleh disandingkan dengan booking VHP? | Tampilkan terpisah, jangan dijumlahkan |
| G4 | Konversi Google Ads | Kolom `conversions`, digabung dari semua akun dengan mata uang yang sama | Aksi mana yang dihitung sebagai konversi? | Hanya booking dan permintaan kamar |
| G5 | Belanja Meta Ads | Kontrak meminta rupiah per tanggal akun | Mata uang, pajak, dan zona waktu akun | Ikuti angka Ads Manager |
| G6 | Sinyal media sosial di briefing | Perubahan mingguan sedikitnya 20% | Apakah batas ini tepat? | Setuju untuk awal |
| G7 | CTR dan biaya per klik | CTR = seluruh klik ÷ seluruh tayangan. Biaya per klik = seluruh belanja ÷ seluruh klik, pada platform dan periode yang sama. Bukan rata-rata harian. Biaya per booking tidak dihitung, karena klik dan booking belum punya kunci penghubung | Setuju? | Setuju |
| G8 | Konversi, biaya per konversi, dan ROAS | Menurut catatan platform itu sendiri. ROAS = nilai konversi ÷ belanja, dari total periode. Selalu disebut “menurut Google Ads” atau “menurut Meta Ads”, tidak dijumlahkan antarplatform, dan tidak dicocokkan dengan booking VHP | Aksi mana yang dihitung, jendela atribusinya, dan berapa target ROAS per platform? | Hanya Purchase, dengan jendela atribusi yang sama setiap bulan |
| G9 | Batas data sebelum memberi saran | Sedikitnya 20 konversi pada periode ini dan periode sebelumnya, dan ROAS turun lebih dari 10% | Apakah batasnya tepat untuk kedua akun? | Setuju, mengikuti Brief AI Office |
| G10 | Reach, CPM, dan biaya per chat | Reach per hari, tidak dijumlahkan. CPM = belanja ÷ tayangan × 1.000. Biaya per chat = belanja ÷ percakapan dimulai | Setuju? | Setuju |
| G11 | Hook rate dan hold rate | Tayangan tiga detik ÷ tayangan iklan video, lalu ThruPlay ÷ tayangan tiga detik. Hanya Meta | Setuju? | Setuju, mengikuti Brief AI Office |
| G12 | Funnel website | Sesi website, sesi yang membuka booking engine, sesi yang mulai memesan, lalu sesi dengan transaksi. Booking conversion = tahap terakhir ÷ tahap pertama. Semuanya dari Google Analytics | Event mana yang menandai setiap tahap? | Tetapkan bersama pengelola website |
| G13 | Funnel WhatsApp | Chat tamu, tanya kamar, lalu terkonfirmasi, menurut W1–W4. Terpisah dari funnel website, karena satuannya percakapan | Setuju? | Setuju |
| G14 | Kata yang layak dikecualikan | Rangkaian satu sampai tiga kata dari search term 30 hari, dengan belanja sedikitnya satu kali sasaran biaya per konversi dan tanpa satu pun konversi. Hanya usulan, selalu diperiksa orang | Berapa sasaran biaya per Purchase? | Setuju dengan caranya, mengikuti Brief AI Office |
| G15 | Search term yang layak ditambahkan | Belum menjadi keyword, sudah menghasilkan konversi, dan ROAS-nya mencapai sasaran | Berapa sasaran ROAS Google Ads? | Ikuti sasaran di Brief AI Office |
| G16 | Headline yang menang | CTR dan konversi di atas median ad group-nya, dengan sedikitnya 1.000 tayangan dan tiga headline di ad group itu. Temanya dari kata di dalam headline: harga, treehouse, romantis, alam, atau lokasi | Apakah daftar temanya cukup? | Setuju untuk awal |
| G17 | ROAS per negara, perangkat, dan jam | Nilai konversi ÷ belanja tiap bagian. Penyesuaian bid hanya diusulkan bila konversinya sedikitnya 20 | Setuju? | Setuju, mengikuti Brief AI Office |
| G18 | Iklan Meta yang dinilai | Belanja sedikitnya dua kali sasaran biaya per booking, atau 5.000 tayangan. Iklan dibandingkan dengan ROAS menurut Meta bila semuanya punya nilai konversi, atau dengan biaya per chat bila belum. Iklan dengan biaya per chat dua kali median disarankan untuk diganti | Berapa sasaran biaya per booking? | Setuju. Selama booking belum dikirim ke Meta, pakai biaya per chat |
| G19 | ROAS riil per penawaran | Revenue booking dari chat yang pesan pertamanya menyebut penawaran itu ÷ belanja iklan penawaran yang sama | Siapa yang mencatat penawaran di setiap chat? | Pakai teks pembuka WhatsApp per campaign |
| G20 | ROAS blended | Revenue semua booking direct, dari booking engine dan WhatsApp tanpa booking ganda ÷ semua belanja iklan di kedua platform. Tidak dijumlahkan dengan ROAS menurut platform | Booking mana yang disebut direct? | Ikuti keputusan V8 |

## Guest Happiness

Pemberi keputusan: pemilik proses Operations, di Issue #10. Aturan lengkapnya ada di [daftar Operations](../rooms/operations-performance/docs/aturan-untuk-konfirmasi.md). Tabel ini hanya memuat yang memengaruhi view.

| Kode | Metrik | Dipakai sekarang | Yang perlu diputuskan | Saran |
| --- | --- | --- | --- | --- |
| H1 | Pita skor | 9–10 happy, 7–8 not sure, 0–6 unhappy. Tanpa skor berarti not sure | Setuju? (aturan 7.1 dan 4.3) | Setuju |
| H2 | Asal skor | Kolom `sentiment` di catatan checkout, 1–10 | Apakah diisi dari jawaban tamu atau penilaian staf? (aturan 4.2) | Sebut “skor tamu” hanya bila berasal dari tamu |
| H3 | Skor dengan insiden terbuka | View mengirim skor asli. Batas 6 dari aturan 7.2 belum diterapkan | Apakah rata-rata memakai skor asli atau skor efektif? | Tampilkan skor asli, dan skor efektif untuk prioritas |
| H4 | Insiden selesai | View menghitung waktu selesai terisi atau status `DONE` | Aturan 6.1 meminta tiga nama dan bukti penutupan. Mana yang berlaku? | Beri nama “ditandai selesai” sampai buktinya tersedia |
| H5 | Insiden berat | Tingkat `high` dan `critical` dari penilaian AI | Apakah penilaian AI boleh dipakai di laporan? | Hanya setelah diperiksa manusia |
| H6 | Ulasan rendah | 6 ke bawah dari 10 atau 3 bintang ke bawah, hanya ulasan penginapan | Setuju? (aturan 5.4) | Setuju |
| H7 | Masalah berulang | Kategori dengan sedikitnya 3 kasus dalam 30 hari, dibandingkan dengan 30 hari sebelumnya. Kategori di luar daftar digabung ke “Lainnya” | Apakah batasnya tepat, dan apa daftar kategori resminya? | Setuju untuk awal |
| H8 | Prioritas perbaikan | Yang paling banyak belum selesai lebih dulu, lalu yang paling sering muncul | Apakah insiden berat harus mendahului? | Ya, setelah H5 diputuskan |
| H9 | Rating gabungan | Rata-rata seluruh ulasan berskor, disetarakan ke skala 10. Platform dengan ulasan lebih banyak lebih berpengaruh | Apakah Google dan Booking.com perlu dipisah di angka utama? | Tampilkan gabungan, rinci per platform |
| H10 | Kamar in-house | Kamar yang ditempati per malam menurut VHP, termasuk complimentary, hanya malam yang sudah selesai. Jumlah tamunya tidak dibaca | Apakah complimentary ikut dihitung? | Ya, karena kamarnya tetap perlu disiapkan |
| H11 | Kamar siap jual | Kamar aktif dikurangi kamar terisi dan out of order, dari Daily Forecast VHP. Baru tersedia untuk Uluwatu | Setuju? | Setuju |
| H12 | Malam yang perlu diperiksa | Kamar terisi dan out of order melebihi kamar aktif, atau jumlah out of order di dua laporan VHP berbeda | Setuju? | Setuju |

### Ditemukan saat audit, belum dihitung

Ada di Guest Happiness Board, belum ada di aplikasi. Keduanya memerlukan sumber yang belum disetujui.

| Kode | Metrik | Menurut acuan | Yang perlu diputuskan | Saran |
| --- | --- | --- | --- | --- |
| H13 | Persentase ulasan | Ulasan Google dan Booking.com dibagi jumlah check-out pada periode yang sama, terhadap target | Apakah targetnya tetap, dan apakah platform lain ikut dihitung? | Ikuti acuan, dan sebut platformnya |
| H14 | Belanja tamu | Belanja per tamu per hari dan per dewasa per malam, terhadap target | Apakah F&B, spa, dan aktivitas digabung, dan dari laporan mana? Dua laporan acuan menghitungnya berbeda | Pilih satu sumber sebelum ditampilkan |

## Prioritas B2B

Pemberi keputusan: pemilik Sales CRM. Aturan lengkapnya ada di [cakupan Sales CRM](sales-crm-scope.md).

| Kode | Metrik | Dipakai sekarang | Yang perlu diputuskan | Saran |
| --- | --- | --- | --- | --- |
| C1 | Peluang diam | 14 hari tanpa kontak, atau belum ada kontak tercatat | Apakah batasnya sama untuk event dan travel agent? | Setuju untuk awal |
| C2 | Urutan tindak lanjut | Giliran kita atau tenggat tiba, lalu perlu ditutup, lalu diam. Kedatangan dalam 30 hari lebih dulu, lalu potensi terbesar | Setuju? | Setuju |
| C4 | Langkah yang belum selesai | Kontak aktif dengan langkah yang tercatat, tenggat yang tertulis, atau giliran kita. Yang sudah pasti hanya dihitung bila masih ada yang harus kita kerjakan | Setuju? | Setuju |
| C5 | Jenis akun | Menurut kolom Type di tab EVENTS. Seluruh baris tab AGENTS dihitung sebagai travel agent | Apakah `Corporate` cukup untuk menandai akun corporate? | Setuju untuk awal |
| C6 | Beban per pemilik | Peluang terbuka per isian Owner. Travel agent tidak ikut, karena tab AGENTS tidak punya kolom pemilik | Apakah AGENTS akan diberi kolom pemilik? | Ya |
| C7 | Antrean email | Email yang belum dibalas, menurut umurnya. Lebih dari 24 jam berarti terlambat | Apakah 24 jam berlaku untuk semua jenis? | 24 jam, dan 4 jam untuk keluhan |

## Keputusan rekomendasi

Pemberi keputusan: manager Sales & Marketing. Aturannya dari Brief AI Office.

| Kode | Metrik | Dipakai sekarang | Yang perlu diputuskan | Saran |
| --- | --- | --- | --- | --- |
| J1 | Kode rekomendasi | `R-tahun-minggu-urutan` menurut minggu ISO, dibuat saat pertama kali diputuskan. Rekomendasi yang sama di versi berikutnya memakai kode yang sama | Setuju? | Setuju |
| J2 | Hasil | Berhasil atau gagal, dicatat manager. Hanya untuk rekomendasi yang disetujui | Siapa yang mencatat hasil? | Orang yang menyetujuinya |
| J3 | Keyakinan per fungsi | Dugaan, mungkin, lalu terbukti. Naik satu tingkat setiap 3 hasil berhasil berturut-turut, turun setelah 2 gagal berturut-turut | Apakah keyakinan dihitung per fungsi atau per jenis rekomendasi? | Per fungsi untuk awal |
| J4 | Prediksi tepat | Angka dan tenggatnya ditetapkan manager saat menyetujui. Tepat bila angka aktualnya mencapai target, atau tidak melebihinya bila targetnya “maksimal”, “di bawah”, atau “turun”. Persentasenya dihitung per bulan. Prediksi tidak dapat diubah setelah hasilnya dicatat | Cukup mencapai ambang, atau perlu rentang selisih? | Mencapai ambang untuk awal |
| J5 | Porsi 70/20/10 | Manager menandai setiap rekomendasi sebagai pola terbukti, variasi, atau ide baru. Porsi bulan itu ditampilkan di samping acuannya, tanpa menolak apa pun | Dihitung menurut jumlah rekomendasi atau menurut anggaran? | Jumlah rekomendasi |

## Setelah diputuskan

Catat jawabannya di Issue #18, atau Issue #10 untuk Guest Happiness, beserta peran pemberi keputusan dan tanggalnya. Aplikasi dan rancangan view lalu disesuaikan sebelum angkanya dibuka.
