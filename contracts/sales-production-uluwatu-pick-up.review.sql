-- Draf untuk review pemilik data.
-- Salin tahap reservasi eligible dari definisi view harian ke CTE daily_reservations.
-- Ganti nama sumber penanda di bawah dengan subkueri itu sebelum review eksekusi.
-- Pertahankan deduplikasi, aturan pembatalan/complimentary, tanggal WITA, satuan
-- IDR, dan identitas pemuatan yang sama. Ambil source_of_business dari baris
-- reservasi yang dipilih oleh aturan harian, termasuk nilai NULL. Pemilik view
-- harus dapat membaca sumber yang ditinjau melalui izin yang sudah ada.

BEGIN;

CREATE VIEW public.ai_office_sales_uluwatu_pickup_pilot
WITH (security_barrier = true) AS
WITH daily AS (
    SELECT
        property, booking_date, booking, room_nights, revenue_booked, last_loaded_at
    FROM public.ai_office_sales_uluwatu_pilot
    WHERE property = 'GRÜN Uluwatu'
      AND booking_date = DATE '2026-12-22'
      AND last_loaded_at IS NOT NULL
),
daily_reservations AS (
    -- Kontrak masukan: satu baris per reservation_id eligible per pemuatan.
    SELECT property, booking_date, reservation_id, source_of_business,
           room_nights, revenue_booked_idr, last_loaded_at
    FROM __replace_with_verified_daily_reservations__
),
eligible AS MATERIALIZED (
    SELECT
        r.reservation_id,
        r.source_of_business::text COLLATE "C" AS source_of_business,
        r.room_nights::numeric AS room_nights,
        r.revenue_booked_idr::numeric AS revenue_booked_idr
    FROM daily_reservations r
    JOIN daily d USING (property, booking_date, last_loaded_at)
),
channels AS (
    SELECT
        source_of_business,
        count(*) AS bookings,
        sum(room_nights) AS room_nights,
        sum(revenue_booked_idr) AS revenue_booked_idr
    FROM eligible
    GROUP BY source_of_business
),
totals AS (
    SELECT
        count(*) AS bookings,
        count(DISTINCT reservation_id) AS unique_bookings,
        count(*) FILTER (
            WHERE room_nights >= 0
              AND room_nights = trunc(room_nights)
              AND revenue_booked_idr >= 0
              AND revenue_booked_idr = trunc(revenue_booked_idr)
        ) AS valid_bookings,
        sum(room_nights) AS room_nights,
        sum(revenue_booked_idr) AS revenue_booked_idr
    FROM eligible
)
SELECT
    d.property,
    d.booking_date AS business_date,
    jsonb_build_object(
        'source', 'VHP via Supabase',
        'period_start', d.booking_date,
        'period_end', d.booking_date,
        'updated_at', d.last_loaded_at,
        'is_complete', false,
        'data', COALESCE((
            SELECT jsonb_agg(
                jsonb_build_object(
                    'source_of_business', c.source_of_business,
                    'bookings', c.bookings,
                    'room_nights', c.room_nights::bigint,
                    'revenue_booked_idr', trunc(c.revenue_booked_idr)::text
                ) ORDER BY c.source_of_business NULLS LAST
            )
            FROM channels c
        ), '[]'::jsonb)
    ) AS pick_up_pilot
FROM daily d CROSS JOIN totals t
WHERE (SELECT count(*) FROM daily) = 1
  AND t.bookings = t.unique_bookings
  AND t.bookings = t.valid_bookings
  AND t.bookings = d.booking
  AND COALESCE(t.room_nights, 0) = d.room_nights
  AND COALESCE(t.revenue_booked_idr, 0) = d.revenue_booked;

REVOKE ALL ON public.ai_office_sales_uluwatu_pickup_pilot
    FROM PUBLIC, anon, authenticated, service_role, ai_office_uluwatu_reader;
GRANT SELECT ON public.ai_office_sales_uluwatu_pickup_pilot
    TO ai_office_uluwatu_reader;

-- Gagalkan transaksi bila default ACL memberi akses ke role lain.
DO $$
BEGIN
    IF EXISTS (
        SELECT 1
        FROM pg_catalog.pg_class r
        CROSS JOIN LATERAL pg_catalog.aclexplode(r.relacl) AS acl
        WHERE r.oid = 'public.ai_office_sales_uluwatu_pickup_pilot'::regclass
          AND acl.grantee <> r.relowner
          AND (
              acl.grantee <> 'ai_office_uluwatu_reader'::regrole
              OR acl.privilege_type <> 'SELECT'
              OR acl.is_grantable
          )
    ) OR has_table_privilege('anon', 'public.ai_office_sales_uluwatu_pickup_pilot', 'SELECT')
      OR has_table_privilege('authenticated', 'public.ai_office_sales_uluwatu_pickup_pilot', 'SELECT')
      OR has_table_privilege('service_role', 'public.ai_office_sales_uluwatu_pickup_pilot', 'SELECT')
    THEN
        RAISE EXCEPTION 'ACL Pick Up pilot perlu ditinjau';
    END IF;
END;
$$;

COMMIT;
