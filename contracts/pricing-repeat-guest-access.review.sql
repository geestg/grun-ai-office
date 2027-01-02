-- Rancangan untuk ditinjau pemilik database dan pemilik data tamu. BELUM DIJALANKAN.
-- Dua view agregat milik GRÜN AI Office, dibaca dari tabel resmi di skema `public`. Rancangan ini tidak memakai,
-- mengubah, atau memberi izin pada skema `hermes`. Keduanya dapat disetujui sendiri-sendiri.
--   ai_office_pricing_pace_v1   dipakai Pricing & Yielding, bentuknya pricing-yielding-v1.schema.json
--   ai_office_repeat_guest_v1   dipakai Repeat Guest, bentuknya repeat-guest-v1.schema.json
-- Email, telepon, dan nama hanya dipakai di dalam view kedua untuk mencocokkan tamu. Tidak satu pun keluar darinya.

BEGIN;

-- 1. On the books, standard pace, dan tahun lalu per malam inap, 120 malam mulai malam ini.
CREATE VIEW public.ai_office_pricing_pace_v1 WITH (security_barrier = true) AS
WITH batas AS (
    SELECT (now() AT TIME ZONE 'Asia/Makassar')::date AS hari_ini
),
kapasitas (kode, property, kamar) AS (
    -- [KEPUTUSAN K1] Isi dengan jumlah kamar jual resmi. Selama kosong, persentase pace juga kosong.
    VALUES ('uluwatu', 'GRÜN Uluwatu', NULL::integer), ('canggu', 'GRÜN Canggu', NULL), ('ubud', 'GRÜN Ubud', NULL)
),
pemuatan_sah AS (
    SELECT load_id, max(inserted_at) AS inserted_at
    FROM public._dlt_loads
    WHERE status = 0
    GROUP BY load_id
),
terbaru AS (
    SELECT *
    FROM (
        SELECT
            k.kode,
            m.inserted_at,
            r.creation_date,
            r.arrival_date,
            r.departure_date,
            coalesce(r.room_qty, 1) AS kamar,
            coalesce(r.total_revenue, 0) / greatest(r.departure_date - r.arrival_date, 1) AS revenue_malam,
            r.reservation_status,
            dense_rank() OVER (
                PARTITION BY k.kode, r.reservation_number ORDER BY m.inserted_at DESC, m.load_id DESC
            ) AS muat_ke
        FROM kapasitas k
        JOIN public.all_reservation_list r ON lower(trim(r.property)) = k.kode
        JOIN pemuatan_sah m ON m.load_id = r._dlt_load_id
    ) semua
    WHERE muat_ke = 1
),
pemuatan AS (
    SELECT kode, max(inserted_at) AS last_loaded_at
    FROM terbaru
    GROUP BY kode
),
malam AS (
    -- Satu baris per reservasi per malam: tahun acuan pace, malam yang sama tahun lalu, dan 120 malam ke depan.
    SELECT t.kode, s.hari::date AS stay_date, t.creation_date, t.kamar, t.revenue_malam
    FROM terbaru t
    CROSS JOIN batas b
    CROSS JOIN LATERAL generate_series(t.arrival_date, t.departure_date - 1, interval '1 day') AS s (hari)
    WHERE t.reservation_status IN ('GUARANTEED', 'IN HOUSE', 'CHECK OUT')
        AND t.departure_date > DATE '2025-01-01'
        AND t.arrival_date <= b.hari_ini + 119
),
jarak AS (
    -- Kamar yang dibooking tepat sekian hari sebelum menginap, per bulan inap di tahun acuan.
    SELECT kode, extract(month FROM stay_date)::integer AS bulan, greatest(stay_date - creation_date, 0) AS hari, sum(kamar) AS kamar
    FROM malam
    WHERE stay_date BETWEEN DATE '2025-01-01' AND DATE '2025-12-31'
    GROUP BY 1, 2, 3
),
pace AS (
    -- Rata-rata kamar yang sudah terjual pada H-0 sampai H-126, per bulan inap seperti di Pricing Cockpit.
    SELECT k.kode, b.bulan, h.hari, coalesce(sum(j.kamar), 0) / extract(day FROM make_date(2025, b.bulan, 1) + interval '1 month - 1 day')::numeric AS kamar
    FROM kapasitas k
    CROSS JOIN generate_series(1, 12) AS b (bulan)
    CROSS JOIN generate_series(0, 126) AS h (hari)
    LEFT JOIN jarak j ON j.kode = k.kode AND j.bulan = b.bulan AND j.hari >= h.hari
    GROUP BY k.kode, b.bulan, h.hari
),
terjual AS (
    SELECT
        m.kode,
        m.stay_date,
        sum(m.kamar) AS kamar,
        -- Booking yang batal dalam 7 hari terakhir tidak terlihat, karena sumber tidak punya tanggal pembatalan.
        sum(m.kamar) FILTER (WHERE m.creation_date <= b.hari_ini - 1) AS kamar_1_hari_lalu,
        sum(m.kamar) FILTER (WHERE m.creation_date <= b.hari_ini - 7) AS kamar_7_hari_lalu,
        sum(m.kamar) FILTER (WHERE m.creation_date <= b.hari_ini - 14) AS kamar_14_hari_lalu,
        sum(m.revenue_malam) AS revenue
    FROM malam m
    CROSS JOIN batas b
    GROUP BY m.kode, m.stay_date
)
SELECT
    k.property,
    n.hari::date AS stay_date,
    k.kamar AS rooms_for_sale,
    coalesce(kini.kamar, 0)::integer AS otb_rooms,
    coalesce(kini.kamar_1_hari_lalu, 0)::integer AS otb_rooms_1d_ago,
    coalesce(kini.kamar_7_hari_lalu, 0)::integer AS otb_rooms_7d_ago,
    coalesce(kini.kamar_14_hari_lalu, 0)::integer AS otb_rooms_14d_ago,
    round(p.kamar / k.kamar * 100, 1) AS standard_pace_pct,
    round(p7.kamar / k.kamar * 100, 1) AS standard_pace_pct_7d_ago,
    round(coalesce(kini.revenue, 0))::bigint AS otb_revenue_idr,
    coalesce(lalu.kamar, 0)::integer AS last_year_rooms,
    round(coalesce(lalu.revenue, 0))::bigint AS last_year_revenue_idr,
    l.last_loaded_at,
    (l.last_loaded_at AT TIME ZONE 'Asia/Makassar')::date = b.hari_ini AS is_complete
FROM batas b
CROSS JOIN kapasitas k
JOIN pemuatan l ON l.kode = k.kode
CROSS JOIN LATERAL generate_series(b.hari_ini, b.hari_ini + 119, interval '1 day') AS n (hari)
JOIN pace p ON p.kode = k.kode AND p.bulan = extract(month FROM n.hari) AND p.hari = n.hari::date - b.hari_ini
JOIN pace p7 ON p7.kode = k.kode AND p7.bulan = extract(month FROM n.hari) AND p7.hari = n.hari::date - b.hari_ini + 7
LEFT JOIN terjual kini ON kini.kode = k.kode AND kini.stay_date = n.hari::date
LEFT JOIN terjual lalu ON lalu.kode = k.kode AND lalu.stay_date = (n.hari - interval '1 year')::date;

-- 2. Tamu berulang GRÜN Uluwatu. Satu baris berisi jumlah saja, dan kelompok di bawah lima tamu tidak dikirim.
CREATE VIEW public.ai_office_repeat_guest_v1 WITH (security_barrier = true) AS
WITH batas AS (
    SELECT (now() AT TIME ZONE 'Asia/Makassar')::date AS hari_ini, DATE '2024-01-01' AS sejak, 5 AS terkecil
),
kontak AS (
    -- Kolom email dan telepon di `guest_activities` kosong di Supabase, jadi keduanya diambil dari daftar reservasi
    -- lewat nomor reservasinya. Properti wajib disebut: nomor yang sama dipakai juga di Canggu dan Ubud.
    SELECT
        reservation_number,
        max(nullif(trim(email_address), '')) AS email,
        max(nullif(trim(phone_number), '')) AS phone_number,
        min(creation_date) AS creation_date
    FROM public.all_reservation_list
    WHERE lower(trim(property)) = 'uluwatu'
    GROUP BY reservation_number
),
inap AS (
    -- [KEPUTUSAN T1] Hanya reservasi berbayar yang tamunya sudah datang.
    SELECT
        g._dlt_id AS id,
        g.arrival,
        greatest(g.departure, g.arrival) AS departure,
        lower(trim(g.guest_name)) AS nama,
        CASE
            WHEN g.clean_sob ILIKE '%direct%' OR g.clean_sob ILIKE '%website%' OR g.clean_sob ILIKE '%whatsapp%' OR g.clean_sob ILIKE '%walk%' THEN 'Direct'
            ELSE coalesce(nullif(trim(g.clean_sob), ''), 'Belum tercatat')
        END AS sumber,
        coalesce(nullif(initcap(trim(g.nationality)), ''), 'Belum tercatat') AS asal,
        greatest(g.arrival - k.creation_date, 0) AS lead_days,
        lower(k.email) AS email,
        right(regexp_replace(coalesce(k.phone_number, ''), '\D', '', 'g'), 9) AS telepon
    FROM public.guest_activities g
    CROSS JOIN batas b
    LEFT JOIN kontak k ON k.reservation_number = g.reservation_number
    WHERE g.room_total_revenue > 0 AND g.arrival BETWEEN b.sejak AND b.hari_ini
        AND coalesce(g.guest_name, '') NOT ILIKE '[INDIVIDUAL RESERVATION]%'
),
kunci AS (
    -- [KEPUTUSAN T2] Email relay OTA dan nomor yang kurang dari sembilan angka tidak mengenali tamu.
    SELECT id, nama, arrival, 'e:' || email AS kunci
    FROM inap
    WHERE email ~ '^[^@\s]+@[^@\s]+\.[a-z]{2,}$'
        AND email !~ '(@guest\.booking\.com|trip\.com|agoda|expedia|traveloka|airbnb|tiket\.com)'
    UNION ALL
    SELECT id, nama, arrival, 't:' || telepon
    FROM inap
    WHERE length(telepon) = 9 AND telepon !~ '^(\d)\1+$'
),
sah AS (
    -- [KEPUTUSAN T3] Kunci milik agen atau kantor: lebih dari tiga nama, atau lebih dari 50 tanggal kedatangan.
    SELECT k.id, k.kunci
    FROM kunci k
    JOIN (
        SELECT kunci
        FROM kunci
        GROUP BY kunci
        HAVING count(DISTINCT nama) <= 3 AND count(DISTINCT arrival) <= 50
    ) pakai USING (kunci)
),
-- Email atau telepon yang sama berarti tamu yang sama. Empat putaran merangkai kunci yang saling terhubung.
p1 AS (SELECT id, kunci, min(m) OVER (PARTITION BY id) AS tamu FROM (SELECT id, kunci, min(id) OVER (PARTITION BY kunci) AS m FROM sah) x),
p2 AS (SELECT id, kunci, min(m) OVER (PARTITION BY id) AS tamu FROM (SELECT id, kunci, min(tamu) OVER (PARTITION BY kunci) AS m FROM p1) x),
p3 AS (SELECT id, kunci, min(m) OVER (PARTITION BY id) AS tamu FROM (SELECT id, kunci, min(tamu) OVER (PARTITION BY kunci) AS m FROM p2) x),
p4 AS (SELECT id, kunci, min(m) OVER (PARTITION BY id) AS tamu FROM (SELECT id, kunci, min(tamu) OVER (PARTITION BY kunci) AS m FROM p3) x),
dikenal AS (
    SELECT i.*, t.tamu
    FROM inap i
    JOIN (SELECT DISTINCT id, tamu FROM p4) t USING (id)
),
urut AS (
    SELECT d.*, max(departure) OVER (PARTITION BY tamu ORDER BY arrival, id ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING) AS sebelumnya
    FROM dikenal d
),
kunjungan AS (
    -- [KEPUTUSAN T4] Inap bersambung atau berjeda paling lama satu hari tetap satu kunjungan.
    SELECT u.*, sum(CASE WHEN sebelumnya IS NULL OR arrival > sebelumnya + 1 THEN 1 ELSE 0 END) OVER (PARTITION BY tamu ORDER BY arrival, id) AS ke
    FROM urut u
),
tamu AS (
    SELECT
        tamu,
        max(ke) AS jumlah,
        (array_agg(sumber ORDER BY arrival DESC, id))[1] AS sumber,
        (array_agg(asal ORDER BY arrival DESC, id))[1] AS asal
    FROM kunjungan
    GROUP BY tamu
),
perjalanan AS (
    -- Satu baris per kunjungan: inap bersambung dihitung sekali, lead time dari booking pertamanya.
    SELECT tamu, ke, (array_agg(lead_days ORDER BY arrival, id))[1] AS lead_days, max(departure) - min(arrival) AS malam
    FROM kunjungan
    GROUP BY tamu, ke
),
pola AS (
    SELECT
        ke >= 2 AS kembali,
        count(*) AS visits,
        percentile_cont(0.5) WITHIN GROUP (ORDER BY lead_days) AS lead_days,
        round(avg(malam), 1) AS nights
    FROM perjalanan
    GROUP BY ke >= 2
),
lain AS (
    -- Tamu Uluwatu yang sama, menurut email atau teleponnya, di dua properti lain.
    SELECT n.label, count(DISTINCT p.tamu) AS guests
    FROM (VALUES ('canggu', 'GRÜN Canggu'), ('ubud', 'GRÜN Ubud')) AS n (kode, label)
    CROSS JOIN batas b
    LEFT JOIN public.all_reservation_list r
        ON lower(trim(r.property)) = n.kode AND r.arrival_date BETWEEN b.sejak AND b.hari_ini
        AND r.reservation_status IN ('IN HOUSE', 'CHECK OUT') AND coalesce(r.complimentary, 0) = 0
    LEFT JOIN p4 p
        ON p.kunci IN ('e:' || lower(trim(r.email_address)), 't:' || right(regexp_replace(coalesce(r.phone_number, ''), '\D', '', 'g'), 9))
    GROUP BY n.label
),
batas_atas AS (
    -- Kelompok kunjungan terbesar yang masih berisi cukup tamu, paling tinggi "5 kunjungan atau lebih".
    SELECT coalesce(max(c), 2) AS puncak
    FROM batas b
    CROSS JOIN generate_series(2, 5) AS c
    WHERE (SELECT count(*) FROM tamu WHERE jumlah >= c) >= b.terkecil
        AND NOT EXISTS (
            SELECT 1 FROM generate_series(2, c - 1) AS n
            WHERE (SELECT count(*) FROM tamu WHERE jumlah = n) < b.terkecil
        )
),
sebaran AS (
    SELECT least(t.jumlah, a.puncak) AS n, a.puncak, count(*) AS guests
    FROM tamu t CROSS JOIN batas_atas a
    WHERE t.jumlah >= 2
    GROUP BY least(t.jumlah, a.puncak), a.puncak
),
kelompok AS (
    SELECT jenis, label, count(*) AS identified, count(*) FILTER (WHERE jumlah >= 2) AS repeat
    FROM (SELECT 'sumber' AS jenis, sumber AS label, jumlah FROM tamu UNION ALL SELECT 'asal', asal, jumlah FROM tamu) x
    GROUP BY jenis, label
),
gabung AS (
    -- Kelompok kecil masuk ke "Lainnya". Bila "Lainnya" sendiri masih kecil, barisnya tidak dikirim.
    SELECT k.jenis, CASE WHEN k.repeat >= b.terkecil THEN k.label ELSE 'Lainnya' END AS label, sum(k.identified) AS identified, sum(k.repeat) AS repeat
    FROM kelompok k CROSS JOIN batas b
    GROUP BY 1, 2, b.terkecil
    HAVING sum(k.identified) >= b.terkecil AND (sum(k.repeat) = 0 OR sum(k.repeat) >= b.terkecil)
),
bulan AS (
    -- Bulan yang terlalu sedikit tamunya dikirim kosong, bukan nol.
    SELECT
        to_char(m.awal, 'YYYY-MM') AS month,
        count(DISTINCT k.tamu) AS identified,
        count(DISTINCT k.tamu) FILTER (WHERE k.ke >= 2) AS repeat
    FROM batas b
    CROSS JOIN LATERAL generate_series(date_trunc('month', b.hari_ini) - interval '11 months', date_trunc('month', b.hari_ini), interval '1 month') AS m (awal)
    LEFT JOIN kunjungan k ON k.arrival >= m.awal AND k.arrival < m.awal + interval '1 month'
    GROUP BY m.awal
),
mendatang AS (
    SELECT
        r.reservation_number,
        bool_or(EXISTS (
            SELECT 1 FROM sah s
            WHERE s.kunci IN ('e:' || lower(trim(r.email_address)), 't:' || right(regexp_replace(coalesce(r.phone_number, ''), '\D', '', 'g'), 9))
        )) AS pernah
    FROM public.all_reservation_list r
    CROSS JOIN batas b
    WHERE lower(trim(r.property)) = 'uluwatu' AND r.reservation_status = 'GUARANTEED'
        AND r.arrival_date > b.hari_ini AND coalesce(r.complimentary, 0) = 0
    GROUP BY r.reservation_number
)
SELECT
    'Supabase VHP'::text AS source,
    'GRÜN Uluwatu'::text AS property,
    b.hari_ini AS as_of,
    b.sejak AS since,
    (SELECT count(*) FROM tamu) AS identified_guests,
    (SELECT count(*) FROM tamu WHERE jumlah >= 2) AS repeat_guests,
    (SELECT count(*) FROM inap i WHERE NOT EXISTS (SELECT 1 FROM sah s WHERE s.id = i.id)) AS stays_without_identity,
    (SELECT count(*) FROM inap) AS paid_stays,
    (SELECT coalesce(jsonb_agg(jsonb_build_object('visits', n || ' kunjungan' || CASE WHEN n = puncak THEN ' atau lebih' ELSE '' END, 'guests', guests) ORDER BY n), '[]') FROM sebaran) AS visits,
    (SELECT jsonb_build_object('bookings', count(*), 'repeat_bookings', count(*) FILTER (WHERE pernah)) FROM mendatang) AS upcoming,
    (SELECT coalesce(jsonb_agg(jsonb_build_object('label', label, 'identified', identified, 'repeat', repeat) ORDER BY identified DESC), '[]') FROM gabung WHERE jenis = 'sumber') AS sources,
    (SELECT coalesce(jsonb_agg(jsonb_build_object('label', label, 'identified', identified, 'repeat', repeat) ORDER BY identified DESC), '[]') FROM gabung WHERE jenis = 'asal') AS segments,
    (SELECT jsonb_agg(jsonb_build_object(
        'month', month,
        'identified', CASE WHEN identified = 0 OR identified >= b.terkecil THEN identified END,
        'repeat', CASE WHEN repeat = 0 OR repeat >= b.terkecil THEN repeat END
    ) ORDER BY month) FROM bulan) AS months,
    (SELECT jsonb_agg(jsonb_build_object(
        'label', j.label, 'visits', coalesce(p.visits, 0), 'lead_days', p.lead_days, 'nights', p.nights
    ) ORDER BY j.kembali) FROM (VALUES (false, 'Tamu baru'), (true, 'Tamu kembali')) AS j (kembali, label) LEFT JOIN pola p USING (kembali)) AS patterns,
    (SELECT coalesce(jsonb_agg(jsonb_build_object('label', label, 'guests', guests) ORDER BY label), '[]')
        FROM lain WHERE guests = 0 OR guests >= b.terkecil) AS elsewhere
FROM batas b;

-- Hanya role pembaca aplikasi yang boleh membaca view. Tabel sumber tetap tertutup baginya.
REVOKE ALL ON public.ai_office_pricing_pace_v1, public.ai_office_repeat_guest_v1
    FROM PUBLIC, anon, authenticated, service_role, ai_office_uluwatu_reader;
GRANT SELECT ON public.ai_office_pricing_pace_v1, public.ai_office_repeat_guest_v1 TO ai_office_uluwatu_reader;

COMMIT;

-- Membatalkan seluruhnya, tanpa menyentuh tabel sumber:
-- DROP VIEW public.ai_office_pricing_pace_v1, public.ai_office_repeat_guest_v1;
