-- Rancangan untuk ditinjau pemilik database. BELUM DIJALANKAN.
-- Lima view agregat untuk seluruh Sales Production (3). Tidak ada nama, kontak, nomor reservasi, atau isi pesan
-- yang keluar. Batas tanggal ada di dalam view, mengikuti hari WITA saat dibaca:
--   tanggal booking, web, dan iklan: hari ini mundur 92 hari, serta 364–434 hari lalu untuk pembanding tahun lalu
--   tanggal inap: malam ini dan 29 malam berikutnya
--   WhatsApp: hari ini mundur 92 hari

BEGIN;

-- 1. Produksi harian per properti dan kanal, menurut tanggal pembuatan booking.
CREATE VIEW public.ai_office_sales_daily_v3 WITH (security_barrier = true) AS
WITH batas AS (
    SELECT (now() AT TIME ZONE 'Asia/Makassar')::date AS hari_ini
),
nama (kode, property) AS (
    VALUES ('uluwatu', 'GRÜN Uluwatu'), ('canggu', 'GRÜN Canggu'), ('ubud', 'GRÜN Ubud')
),
pemuatan AS (
    SELECT n.kode, n.property, min(r.creation_date) AS awal, max(l.inserted_at) AS last_loaded_at
    FROM nama n
    JOIN public.all_reservation_list r ON lower(trim(r.property)) = n.kode
    LEFT JOIN public._dlt_loads l ON l.load_id = r._dlt_load_id AND l.status = 0
    GROUP BY n.kode, n.property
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
        r.reservation_status <> 'CANCEL RESERVATION' AND coalesce(r.complimentary, 0) = 0 AS dihitung,
        r.reservation_status = 'CANCEL RESERVATION' AS batal
    FROM kalender k
    JOIN public.all_reservation_list r
        ON r.creation_date = k.business_date AND lower(trim(r.property)) = k.kode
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
LEFT JOIN kanal c USING (kode, business_date)
WHERE k.last_loaded_at IS NOT NULL;

-- 2. Kamar terjual per malam inap: kedatangan ≤ malam < keberangkatan, termasuk complimentary.
CREATE VIEW public.ai_office_on_the_books_v1 WITH (security_barrier = true) AS
WITH batas AS (
    SELECT (now() AT TIME ZONE 'Asia/Makassar')::date AS hari_ini
),
nama (kode, property) AS (
    VALUES ('uluwatu', 'GRÜN Uluwatu'), ('canggu', 'GRÜN Canggu'), ('ubud', 'GRÜN Ubud')
),
pemuatan AS (
    SELECT n.kode, n.property, max(l.inserted_at) AS last_loaded_at
    FROM nama n
    JOIN public.all_reservation_list r ON lower(trim(r.property)) = n.kode
    JOIN public._dlt_loads l ON l.load_id = r._dlt_load_id AND l.status = 0
    GROUP BY n.kode, n.property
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
LEFT JOIN public.all_reservation_list r
    ON lower(trim(r.property)) = p.kode
    AND r.arrival_date <= m.malam::date
    AND r.departure_date > m.malam::date
    AND r.reservation_status <> 'CANCEL RESERVATION' -- tambahkan kode status tentative dari pemilik VHP di sini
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
    FROM public.site_overview_analytic
    WHERE property_name = 'grunresorts'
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
        FROM public.traffic_by_source_analytic
        WHERE property_name = 'grunresorts'
    ) t
    GROUP BY report_date
),
pesanan AS (
    SELECT report_date, sum(transactions) AS transactions, round(sum(revenue)::numeric)::text AS revenue
    FROM public.bookings_analytic
    WHERE property_name = 'grunresorts'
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
FROM public.account_performance_ads a
CROSS JOIN (SELECT (now() AT TIME ZONE 'Asia/Makassar')::date AS hari_ini) b
WHERE a.report_date BETWEEN b.hari_ini - 92 AND b.hari_ini
    OR a.report_date BETWEEN b.hari_ini - 434 AND b.hari_ini - 364
GROUP BY a.report_date, a.account_currency;

-- Hanya role pembaca aplikasi yang boleh membaca view. Tabel sumber tetap tertutup baginya.
REVOKE ALL ON
    public.ai_office_sales_daily_v3,
    public.ai_office_on_the_books_v1,
    public.ai_office_whatsapp_hourly_v1,
    public.ai_office_web_daily_v1,
    public.ai_office_google_ads_daily_v1
    FROM PUBLIC, anon, authenticated, service_role, ai_office_uluwatu_reader;
GRANT SELECT ON
    public.ai_office_sales_daily_v3,
    public.ai_office_on_the_books_v1,
    public.ai_office_whatsapp_hourly_v1,
    public.ai_office_web_daily_v1,
    public.ai_office_google_ads_daily_v1
    TO ai_office_uluwatu_reader;

COMMIT;
