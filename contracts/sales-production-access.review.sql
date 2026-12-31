-- Rancangan untuk ditinjau pemilik database. BELUM DIJALANKAN.
-- Delapan view agregat milik GRÜN AI Office, dibaca langsung dari tabel resmi di skema `public`. Yang kedelapan
-- menunggu jam booking dari VHP. Rancangan ini tidak memakai, mengubah, atau memberi izin pada skema `hermes`.
-- Tidak ada nama, kontak, nomor reservasi, atau isi pesan yang keluar. Batas tanggal ada di dalam view, mengikuti hari WITA saat dibaca:
--   tanggal booking, web, dan iklan: hari ini mundur 92 hari, serta 364–434 hari lalu untuk pembanding tahun lalu
--   tanggal inap: malam ini dan 29 malam berikutnya (On the Books), 92 malam terakhir (Room Production)
--   WhatsApp dan Guest Happiness: hari ini mundur 92 hari
--   produksi per jam: hari ini mundur 56 hari, yaitu delapan pekan untuk hari yang sama

BEGIN;

-- 1. Produksi harian per properti dan kanal, menurut tanggal pembuatan booking.
CREATE VIEW public.ai_office_sales_daily_v3 WITH (security_barrier = true) AS
WITH batas AS (
    SELECT (now() AT TIME ZONE 'Asia/Makassar')::date AS hari_ini
),
nama (kode, property) AS (
    VALUES ('uluwatu', 'GRÜN Uluwatu'), ('canggu', 'GRÜN Canggu'), ('ubud', 'GRÜN Ubud')
),
pemuatan_sah AS (
    SELECT load_id, max(inserted_at) AS inserted_at
    FROM public._dlt_loads
    WHERE status = 0
    GROUP BY load_id
),
terbaru AS (
    -- Satu reservasi dapat muncul di beberapa pemuatan. Hanya pemuatan terakhirnya yang dipakai.
    SELECT *
    FROM (
        SELECT
            n.kode,
            n.property AS nama_property,
            m.inserted_at,
            r.*,
            dense_rank() OVER (
                PARTITION BY n.kode, r.reservation_number ORDER BY m.inserted_at DESC, m.load_id DESC
            ) AS muat_ke
        FROM nama n
        JOIN public.all_reservation_list r ON lower(trim(r.property)) = n.kode
        JOIN pemuatan_sah m ON m.load_id = r._dlt_load_id
    ) semua
    WHERE muat_ke = 1
),
pemuatan AS (
    SELECT kode, nama_property AS property, min(creation_date) AS awal, max(inserted_at) AS last_loaded_at
    FROM terbaru
    GROUP BY kode, nama_property
),
kalender AS (
    SELECT p.*, t.hari::date AS business_date
    FROM batas b
    CROSS JOIN pemuatan p
    CROSS JOIN LATERAL (
        SELECT generate_series(b.hari_ini - 92, b.hari_ini, interval '1 day')
        UNION ALL
        SELECT generate_series(b.hari_ini - 434, b.hari_ini - 364, interval '1 day')
    ) AS t (hari)
    WHERE t.hari::date >= p.awal
),
sumber AS (
    SELECT
        k.kode,
        k.business_date,
        coalesce(r.channel_detail, 'Other')::text COLLATE "C" AS channel_detail,
        r.reservation_number,
        coalesce(r.nights, 0) * coalesce(r.room_qty, 1) AS room_nights,
        round(coalesce(r.total_revenue, 0)) AS revenue,
        -- Mengikuti HTML acuan. TENTATIVE, NO SHOW, dan ROOM SHARER ikut terhitung sampai pemilik VHP memutuskan.
        r.reservation_status <> 'CANCEL RESERVATION' AND coalesce(r.complimentary, 0) = 0 AS dihitung,
        r.reservation_status = 'CANCEL RESERVATION' AS batal
    FROM kalender k
    JOIN terbaru r ON r.creation_date = k.business_date AND r.kode = k.kode
),
harian AS (
    SELECT
        kode,
        business_date,
        count(DISTINCT reservation_number) FILTER (WHERE dihitung) AS bookings,
        sum(room_nights) FILTER (WHERE dihitung) AS room_nights,
        sum(revenue) FILTER (WHERE dihitung) AS revenue,
        count(DISTINCT reservation_number) FILTER (WHERE batal) AS cancelled_bookings,
        sum(room_nights) FILTER (WHERE batal) AS cancelled_room_nights
    FROM sumber
    GROUP BY kode, business_date
),
kanal AS (
    SELECT
        kode,
        business_date,
        jsonb_agg(jsonb_build_object(
            'channel_detail', channel_detail,
            'bookings', bookings,
            'room_nights', trunc(room_nights),
            'revenue_booked_idr', revenue::text
        ) ORDER BY channel_detail) AS channels
    FROM (
        SELECT
            kode,
            business_date,
            channel_detail,
            count(DISTINCT reservation_number) AS bookings,
            sum(room_nights) AS room_nights,
            sum(revenue) AS revenue
        FROM sumber
        WHERE dihitung
        GROUP BY kode, business_date, channel_detail
    ) per_kanal
    GROUP BY kode, business_date
)
SELECT
    k.property,
    k.business_date,
    coalesce(h.bookings, 0) AS bookings,
    trunc(coalesce(h.room_nights, 0)) AS room_nights,
    coalesce(h.revenue, 0)::text AS revenue_booked_idr,
    coalesce(h.cancelled_bookings, 0) AS cancelled_bookings,
    trunc(coalesce(h.cancelled_room_nights, 0)) AS cancelled_room_nights,
    k.last_loaded_at,
    -- Hari dianggap lengkap bila ada pemuatan berhasil pada hari WITA sesudahnya.
    coalesce(k.business_date < (k.last_loaded_at AT TIME ZONE 'Asia/Makassar')::date, false) AS is_complete,
    jsonb_build_object(
        'last_loaded_at', k.last_loaded_at,
        'channels', coalesce(c.channels, '[]'::jsonb)
    ) AS pick_up
FROM kalender k
LEFT JOIN harian h USING (kode, business_date)
LEFT JOIN kanal c USING (kode, business_date);

-- 2. Kamar terjual per malam inap: kedatangan ≤ malam < keberangkatan, termasuk complimentary.
CREATE VIEW public.ai_office_on_the_books_v1 WITH (security_barrier = true) AS
WITH batas AS (
    SELECT (now() AT TIME ZONE 'Asia/Makassar')::date AS hari_ini
),
nama (kode, property) AS (
    VALUES ('uluwatu', 'GRÜN Uluwatu'), ('canggu', 'GRÜN Canggu'), ('ubud', 'GRÜN Ubud')
),
pemuatan_sah AS (
    SELECT load_id, max(inserted_at) AS inserted_at
    FROM public._dlt_loads
    WHERE status = 0
    GROUP BY load_id
),
terbaru AS (
    -- Satu reservasi dapat muncul di beberapa pemuatan. Hanya pemuatan terakhirnya yang dipakai.
    SELECT *
    FROM (
        SELECT
            n.kode,
            n.property AS nama_property,
            m.inserted_at,
            r.*,
            dense_rank() OVER (
                PARTITION BY n.kode, r.reservation_number ORDER BY m.inserted_at DESC, m.load_id DESC
            ) AS muat_ke
        FROM nama n
        JOIN public.all_reservation_list r ON lower(trim(r.property)) = n.kode
        JOIN pemuatan_sah m ON m.load_id = r._dlt_load_id
    ) semua
    WHERE muat_ke = 1
),
pemuatan AS (
    SELECT kode, nama_property AS property, max(inserted_at) AS last_loaded_at
    FROM terbaru
    GROUP BY kode, nama_property
)
SELECT
    p.property,
    m.malam::date AS stay_date,
    coalesce(sum(coalesce(r.room_qty, 1)), 0)::integer AS rooms,
    coalesce(sum(coalesce(r.room_qty, 1)) FILTER (WHERE r.creation_date >= b.hari_ini - 7), 0)::integer
        AS rooms_booked_last_7_days,
    p.last_loaded_at,
    (p.last_loaded_at AT TIME ZONE 'Asia/Makassar')::date = b.hari_ini AS is_complete
FROM batas b
CROSS JOIN pemuatan p
CROSS JOIN LATERAL generate_series(b.hari_ini, b.hari_ini + 29, interval '1 day') AS m (malam)
LEFT JOIN terbaru r
    ON r.kode = p.kode
    AND r.arrival_date <= m.malam::date
    AND r.departure_date > m.malam::date
    -- Sama dengan Morning Board dan Daily Forecast VHP: tanpa TENTATIVE, NO SHOW, dan ROOM SHARER.
    AND r.reservation_status IN ('GUARANTEED', 'IN HOUSE', 'CHECK OUT')
GROUP BY p.property, m.malam, p.last_loaded_at, b.hari_ini;

-- 3. Jumlah percakapan WhatsApp per jam, menurut pesan pertama.
CREATE VIEW public.ai_office_whatsapp_hourly_v1 WITH (security_barrier = true) AS
SELECT
    w.business_date,
    w.hour,
    count(*) FILTER (WHERE coalesce(w.conversation_type, '') NOT IN ('internal', 'complaint')) AS guest_chats,
    count(*) FILTER (WHERE w.conversation_type = 'room_reservation') AS room_enquiries,
    count(*) FILTER (
        WHERE w.conversation_type = 'room_reservation'
            AND (w.funnel_stage IN ('confirmed', 'booked', 'post_stay') OR w.status = 'confirmed')
    ) AS confirmed_enquiries,
    (SELECT max(last_msg_ts) FROM public.wa_conversations) AS updated_at
FROM (
    SELECT
        (first_msg_ts AT TIME ZONE 'Asia/Makassar')::date AS business_date,
        extract(hour FROM first_msg_ts AT TIME ZONE 'Asia/Makassar')::integer AS hour,
        conversation_type,
        funnel_stage,
        status
    FROM public.wa_conversations
    WHERE contact_kind = 'guest'
) w
WHERE w.business_date BETWEEN (now() AT TIME ZONE 'Asia/Makassar')::date - 92
    AND (now() AT TIME ZONE 'Asia/Makassar')::date
GROUP BY w.business_date, w.hour;

-- 4. Google Analytics harian untuk grunresorts.
CREATE VIEW public.ai_office_web_daily_v1 WITH (security_barrier = true) AS
WITH batas AS (
    SELECT (now() AT TIME ZONE 'Asia/Makassar')::date AS hari_ini
),
sesi AS (
    SELECT report_date, sum(sessions) AS sessions, max(loaded_at) AS updated_at, bool_and(is_final) AS is_complete
    FROM (
        SELECT report_date, sessions, loaded_at, is_final, dense_rank() OVER (
            PARTITION BY report_date ORDER BY snapshot_date DESC NULLS LAST
        ) AS snapshot_ke
        FROM public.site_overview_analytic
        WHERE property_name = 'grunresorts'
    ) s
    WHERE snapshot_ke = 1 -- satu tanggal dapat punya beberapa snapshot
    GROUP BY report_date
),
asal AS (
    SELECT
        report_date,
        coalesce(sum(sessions) FILTER (WHERE NOT berbayar), 0) AS organic_sessions,
        coalesce(sum(sessions) FILTER (WHERE berbayar), 0) AS paid_sessions
    FROM (
        SELECT
            report_date,
            sessions,
            coalesce(traffic_medium ~* '(cpc|ppc|paid|ads|display|cpm)', false)
                OR coalesce(channel_group ILIKE 'paid%', false)
                OR coalesce(channel_group IN ('Cross-network', 'Display'), false) AS berbayar
        FROM (
            SELECT report_date, sessions, traffic_medium, channel_group, dense_rank() OVER (
                PARTITION BY report_date ORDER BY snapshot_date DESC NULLS LAST
            ) AS snapshot_ke
            FROM public.traffic_by_source_analytic
            WHERE property_name = 'grunresorts'
        ) s
        WHERE snapshot_ke = 1
    ) t
    GROUP BY report_date
),
pesanan AS (
    SELECT report_date, sum(transactions) AS transactions, round(sum(revenue)::numeric)::text AS revenue
    FROM (
        SELECT report_date, transactions, revenue, dense_rank() OVER (
            PARTITION BY report_date ORDER BY snapshot_date DESC NULLS LAST
        ) AS snapshot_ke
        FROM public.bookings_analytic
        WHERE property_name = 'grunresorts'
    ) s
    WHERE snapshot_ke = 1
    GROUP BY report_date
)
SELECT
    s.report_date AS business_date,
    s.sessions,
    a.organic_sessions,
    a.paid_sessions,
    p.transactions,
    p.revenue,
    s.updated_at,
    s.is_complete
FROM batas b
JOIN sesi s
    ON s.report_date BETWEEN b.hari_ini - 92 AND b.hari_ini
    OR s.report_date BETWEEN b.hari_ini - 434 AND b.hari_ini - 364
LEFT JOIN asal a USING (report_date)
LEFT JOIN pesanan p USING (report_date);

-- 5. Google Ads harian. Dikerjakan paling akhir di aplikasi.
CREATE VIEW public.ai_office_google_ads_daily_v1 WITH (security_barrier = true) AS
SELECT
    a.report_date AS business_date,
    a.account_currency,
    sum(a.impressions) AS impressions,
    sum(a.clicks) AS clicks,
    round(sum(a.cost)::numeric, 2) AS cost,
    round(sum(a.conversions)::numeric, 1) AS conversions,
    round(sum(a.conversion_value)::numeric, 2) AS conversion_value,
    max(a.loaded_at) AS updated_at,
    bool_and(a.is_final) AS is_complete
FROM (
    SELECT *, dense_rank() OVER (
        PARTITION BY report_date, customer_id ORDER BY snapshot_date DESC NULLS LAST
    ) AS snapshot_ke
    FROM public.account_performance_ads
) a
CROSS JOIN (SELECT (now() AT TIME ZONE 'Asia/Makassar')::date AS hari_ini) b
WHERE a.snapshot_ke = 1
    AND (
        a.report_date BETWEEN b.hari_ini - 92 AND b.hari_ini
        OR a.report_date BETWEEN b.hari_ini - 434 AND b.hari_ini - 364
    )
GROUP BY a.report_date, a.account_currency;

-- 6. Room Production: kamar terjual dan revenue per malam inap yang sudah lewat, 92 malam terakhir.
CREATE VIEW public.ai_office_room_production_v1 WITH (security_barrier = true) AS
WITH batas AS (
    SELECT (now() AT TIME ZONE 'Asia/Makassar')::date AS hari_ini
),
nama (kode, property) AS (
    VALUES ('uluwatu', 'GRÜN Uluwatu'), ('canggu', 'GRÜN Canggu'), ('ubud', 'GRÜN Ubud')
),
pemuatan_sah AS (
    SELECT load_id, max(inserted_at) AS inserted_at
    FROM public._dlt_loads
    WHERE status = 0
    GROUP BY load_id
),
terbaru AS (
    -- Satu reservasi dapat muncul di beberapa pemuatan. Hanya pemuatan terakhirnya yang dipakai.
    SELECT *
    FROM (
        SELECT
            n.kode,
            n.property AS nama_property,
            m.inserted_at,
            r.*,
            dense_rank() OVER (
                PARTITION BY n.kode, r.reservation_number ORDER BY m.inserted_at DESC, m.load_id DESC
            ) AS muat_ke
        FROM nama n
        JOIN public.all_reservation_list r ON lower(trim(r.property)) = n.kode
        JOIN pemuatan_sah m ON m.load_id = r._dlt_load_id
    ) semua
    WHERE muat_ke = 1
),
pemuatan AS (
    SELECT kode, nama_property AS property, min(arrival_date) AS awal, max(inserted_at) AS last_loaded_at
    FROM terbaru
    GROUP BY kode, nama_property
)
SELECT
    p.property,
    m.malam::date AS stay_date,
    coalesce(sum(coalesce(r.room_qty, 1)), 0)::integer AS rooms,
    coalesce(sum(coalesce(r.room_qty, 1)) FILTER (WHERE coalesce(r.complimentary, 0) > 0), 0)::integer AS complimentary_rooms,
    -- Revenue reservasi dibagi rata ke setiap malamnya, jadi jumlah seluruh malam sama dengan total reservasi.
    round(coalesce(sum(r.total_revenue / nullif(r.nights, 0)), 0))::text AS room_revenue_idr,
    p.last_loaded_at,
    m.malam::date < (p.last_loaded_at AT TIME ZONE 'Asia/Makassar')::date AS is_complete
FROM batas b
CROSS JOIN pemuatan p
CROSS JOIN LATERAL generate_series(b.hari_ini - 92, b.hari_ini - 1, interval '1 day') AS m (malam)
LEFT JOIN terbaru r
    ON r.kode = p.kode
    AND r.arrival_date <= m.malam::date
    AND r.departure_date > m.malam::date
    AND r.reservation_status IN ('IN HOUSE', 'CHECK OUT')
WHERE m.malam::date >= p.awal
GROUP BY p.property, m.malam, p.last_loaded_at;

-- 7. Guest Happiness harian. Hanya jumlah: tanpa nama, kamar, nomor reservasi, komentar, atau nama petugas.
-- [USULAN] Mengikuti pita Operations: 9–10 happy, 7–8 not sure, 0–6 unhappy. Checkout tanpa skor juga not sure.
-- Ulasan rendah berarti 6 ke bawah dari 10, atau 3 bintang ke bawah. Skala 5 dikonversi ke 10 dulu.
CREATE VIEW public.ai_office_guest_happiness_daily_v1 WITH (security_barrier = true) AS
WITH batas AS (
    SELECT (now() AT TIME ZONE 'Asia/Makassar')::date AS hari_ini
),
nama (kode, property) AS (
    VALUES ('uluwatu', 'GRÜN Uluwatu'), ('canggu', 'GRÜN Canggu'), ('ubud', 'GRÜN Ubud')
),
checkout AS (
    SELECT
        property AS kode,
        (closed_at AT TIME ZONE 'Asia/Makassar')::date AS hari,
        count(*) AS jumlah,
        count(sentiment) AS berskor,
        sum(sentiment) AS total_skor,
        count(*) FILTER (WHERE sentiment >= 9) AS puas,
        count(*) FILTER (WHERE sentiment <= 6) AS rendah,
        count(*) FILTER (WHERE asked_review) AS diminta_ulasan
    FROM public.checkout_capture
    GROUP BY 1, 2
),
glitch AS (
    SELECT
        property AS kode,
        (created_at AT TIME ZONE 'Asia/Makassar')::date AS hari,
        count(*) AS jumlah,
        count(*) FILTER (WHERE ai_severity IN ('high', 'critical')) AS berat,
        count(*) FILTER (WHERE resolved_at IS NOT NULL OR status = 'DONE') AS selesai,
        count(*) FILTER (WHERE recovery_at IS NOT NULL) AS dipulihkan
    FROM public.glitch_submissions
    WHERE status <> 'ARCHIVED'
    GROUP BY 1, 2
),
ulasan AS (
    SELECT
        property AS kode,
        (created_at_platform AT TIME ZONE 'Asia/Makassar')::date AS hari,
        count(*) AS jumlah,
        count(score) AS berskor,
        sum(score * 10 / scale) AS total_skor,
        count(*) FILTER (WHERE score * 10 / scale <= 6) AS rendah,
        count(*) FILTER (WHERE score * 10 / scale <= 6 AND NOT has_reply) AS rendah_belum_dibalas
    FROM public.review
    WHERE venue_kind = 'stay'
    GROUP BY 1, 2
),
awal AS (
    -- Sebelum catatan pertama, nilainya NULL (belum tersedia), bukan nol.
    SELECT
        n.kode,
        n.property,
        (SELECT min(hari) FROM checkout c WHERE c.kode = n.kode) AS checkout,
        (SELECT min(hari) FROM glitch g WHERE g.kode = n.kode) AS glitch,
        (SELECT min(hari) FROM ulasan u WHERE u.kode = n.kode) AS ulasan,
        (SELECT max(updated_at) FROM public.checkout_capture c WHERE c.property = n.kode) AS checkout_updated_at,
        (SELECT max(updated_at) FROM public.glitch_submissions g WHERE g.property = n.kode) AS glitch_updated_at,
        (SELECT max(synced_at) FROM public.review u WHERE u.property = n.kode AND u.venue_kind = 'stay') AS review_updated_at
    FROM nama n
)
SELECT
    a.property,
    t.hari::date AS business_date,
    CASE WHEN t.hari::date >= a.checkout THEN coalesce(c.jumlah, 0) END AS checkouts,
    CASE WHEN t.hari::date >= a.checkout THEN coalesce(c.berskor, 0) END AS scored_checkouts,
    c.total_skor AS checkout_score_sum,
    CASE WHEN t.hari::date >= a.checkout THEN coalesce(c.puas, 0) END AS happy_checkouts,
    CASE WHEN t.hari::date >= a.checkout THEN coalesce(c.rendah, 0) END AS unhappy_checkouts,
    CASE WHEN t.hari::date >= a.checkout THEN coalesce(c.diminta_ulasan, 0) END AS asked_review,
    CASE WHEN t.hari::date >= a.glitch THEN coalesce(g.jumlah, 0) END AS glitches,
    CASE WHEN t.hari::date >= a.glitch THEN coalesce(g.berat, 0) END AS severe_glitches,
    CASE WHEN t.hari::date >= a.glitch THEN coalesce(g.selesai, 0) END AS resolved_glitches,
    CASE WHEN t.hari::date >= a.glitch THEN coalesce(g.dipulihkan, 0) END AS recovered_glitches,
    CASE WHEN t.hari::date >= a.ulasan THEN coalesce(u.jumlah, 0) END AS reviews,
    CASE WHEN t.hari::date >= a.ulasan THEN coalesce(u.berskor, 0) END AS scored_reviews,
    round(u.total_skor, 1) AS review_score_sum,
    CASE WHEN t.hari::date >= a.ulasan THEN coalesce(u.rendah, 0) END AS low_reviews,
    CASE WHEN t.hari::date >= a.ulasan THEN coalesce(u.rendah_belum_dibalas, 0) END AS unanswered_low_reviews,
    a.checkout_updated_at,
    a.glitch_updated_at,
    a.review_updated_at,
    t.hari::date < b.hari_ini AS is_complete
FROM batas b
CROSS JOIN awal a
CROSS JOIN LATERAL generate_series(b.hari_ini - 92, b.hari_ini, interval '1 day') AS t (hari)
LEFT JOIN checkout c ON c.kode = a.kode AND c.hari = t.hari::date
LEFT JOIN glitch g ON g.kode = a.kode AND g.hari = t.hari::date
LEFT JOIN ulasan u ON u.kode = a.kode AND u.hari = t.hari::date;

-- Hanya role pembaca aplikasi yang boleh membaca view. Tabel sumber tetap tertutup baginya.
REVOKE ALL ON
    public.ai_office_sales_daily_v3,
    public.ai_office_on_the_books_v1,
    public.ai_office_whatsapp_hourly_v1,
    public.ai_office_web_daily_v1,
    public.ai_office_google_ads_daily_v1,
    public.ai_office_room_production_v1,
    public.ai_office_guest_happiness_daily_v1
    FROM PUBLIC, anon, authenticated, service_role, ai_office_uluwatu_reader;
GRANT SELECT ON
    public.ai_office_sales_daily_v3,
    public.ai_office_on_the_books_v1,
    public.ai_office_whatsapp_hourly_v1,
    public.ai_office_web_daily_v1,
    public.ai_office_google_ads_daily_v1,
    public.ai_office_room_production_v1,
    public.ai_office_guest_happiness_daily_v1
    TO ai_office_uluwatu_reader;

COMMIT;

-- Membatalkan seluruhnya, tanpa menyentuh tabel sumber:
-- DROP VIEW public.ai_office_sales_daily_v3, public.ai_office_on_the_books_v1, public.ai_office_whatsapp_hourly_v1,
--     public.ai_office_web_daily_v1, public.ai_office_google_ads_daily_v1, public.ai_office_room_production_v1,
--     public.ai_office_guest_happiness_daily_v1;

-- 8. Produksi VHP per jam. BELUM DAPAT DIBUAT: `all_reservation_list` dan API VHP V1.0.1 hanya punya tanggal
-- pembuatan, dan VHP dimuat tiga kali sehari (sekitar 07:57, 12:57, 18:57 WITA). Pilih salah satu sumber jam:
--   a. Kolom `creation_time time` (WITA) dari VHP di `all_reservation_list`, dimuat setiap jam. Rancangannya di bawah.
--   b. Bila VHP tidak menyediakannya: pemuatan setiap jam, dan tiap pemuatan menyimpan total hari berjalan per
--      properti. Produksi satu jam adalah selisih dua pemuatan berurutan, jadi jamnya adalah jam tercatat di Supabase.
-- Bentuk hasil keduanya sama. Jalankan sebagai transaksi terpisah setelah sumbernya ada.
/*
BEGIN;
CREATE VIEW public.ai_office_sales_hourly_v1 WITH (security_barrier = true) AS
WITH batas AS (
    SELECT (now() AT TIME ZONE 'Asia/Makassar')::date AS hari_ini
),
nama (kode, property) AS (
    VALUES ('uluwatu', 'GRÜN Uluwatu'), ('canggu', 'GRÜN Canggu'), ('ubud', 'GRÜN Ubud')
),
pemuatan_sah AS (
    SELECT load_id, max(inserted_at) AS inserted_at
    FROM public._dlt_loads
    WHERE status = 0
    GROUP BY load_id
),
terbaru AS (
    -- Satu reservasi dapat muncul di beberapa pemuatan. Hanya pemuatan terakhirnya yang dipakai.
    SELECT *
    FROM (
        SELECT
            n.kode,
            n.property AS nama_property,
            m.inserted_at,
            r.*,
            dense_rank() OVER (
                PARTITION BY n.kode, r.reservation_number ORDER BY m.inserted_at DESC, m.load_id DESC
            ) AS muat_ke
        FROM nama n
        JOIN public.all_reservation_list r ON lower(trim(r.property)) = n.kode
        JOIN pemuatan_sah m ON m.load_id = r._dlt_load_id
    ) semua
    WHERE muat_ke = 1
)
SELECT
    r.nama_property AS property,
    r.creation_date AS business_date,
    extract(hour FROM r.creation_time)::integer AS hour, -- NULL: jam tidak tercatat, tidak dimasukkan ke jam 0
    count(DISTINCT r.reservation_number) AS bookings,
    trunc(sum(coalesce(r.nights, 0) * coalesce(r.room_qty, 1))) AS room_nights,
    sum(round(coalesce(r.total_revenue, 0)))::text AS revenue_booked_idr,
    (SELECT max(t.inserted_at) FROM terbaru t WHERE t.kode = r.kode) AS last_loaded_at
FROM terbaru r
CROSS JOIN batas b
WHERE r.creation_date BETWEEN b.hari_ini - 56 AND b.hari_ini
    AND r.reservation_status <> 'CANCEL RESERVATION'
    AND coalesce(r.complimentary, 0) = 0
GROUP BY r.kode, r.nama_property, r.creation_date, extract(hour FROM r.creation_time);

REVOKE ALL ON public.ai_office_sales_hourly_v1
    FROM PUBLIC, anon, authenticated, service_role, ai_office_uluwatu_reader;
GRANT SELECT ON public.ai_office_sales_hourly_v1 TO ai_office_uluwatu_reader;
COMMIT;
*/
