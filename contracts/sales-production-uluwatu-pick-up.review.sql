BEGIN;

CREATE VIEW public.ai_office_sales_uluwatu_pickup_pilot
WITH (security_barrier = true) AS
WITH sumber AS (
    SELECT
        source_of_business::text COLLATE "C" AS source_of_business,
        reservation_number,
        nights::numeric * room_qty AS room_nights,
        total_revenue::numeric AS revenue_booked,
        _dlt_load_id,
        reservation_status <> 'CANCEL RESERVATION'
            AND coalesce(complimentary, 0) = 0 AS dihitung
    FROM public.all_reservation_list
    WHERE creation_date = DATE '2026-12-22'
      AND lower(trim(property)) IN ('uluwatu', 'grün uluwatu', 'grun uluwatu')
),
pemuatan AS (
    SELECT max(l.inserted_at) AS last_loaded_at
    FROM public._dlt_loads l
    WHERE l.status = 0
      AND EXISTS (
          SELECT 1 FROM sumber s WHERE s._dlt_load_id = l.load_id
      )
),
agregat AS (
    SELECT
        GROUPING(source_of_business) = 1 AS baris_total,
        source_of_business,
        CASE WHEN count(*) > 0 THEN
            count(DISTINCT reservation_number) FILTER (WHERE dihitung)
        END AS booking,
        sum(room_nights) FILTER (WHERE dihitung) AS room_nights,
        sum(revenue_booked) FILTER (WHERE dihitung) AS revenue_booked
    FROM sumber
    GROUP BY GROUPING SETS ((source_of_business), ())
    HAVING GROUPING(source_of_business) = 1
        OR count(*) FILTER (WHERE dihitung) > 0
),
harian AS (
    SELECT
        property, booking_date, booking, room_nights, revenue_booked, last_loaded_at
    FROM public.ai_office_sales_uluwatu_pilot
    WHERE property = 'GRÜN Uluwatu'
      AND booking_date = DATE '2026-12-22'
      AND last_loaded_at IS NOT NULL
),
kanal AS (
    SELECT
        sum(booking) AS booking,
        sum(room_nights) AS room_nights,
        sum(revenue_booked) AS revenue_booked,
        bool_and(
            room_nights IS NOT NULL
            AND room_nights >= 0
            AND room_nights = trunc(room_nights)
            AND revenue_booked IS NOT NULL
            AND revenue_booked >= 0
            AND revenue_booked = trunc(revenue_booked)
        ) AS metrik_valid,
        jsonb_agg(
            jsonb_build_object(
                'source_of_business', source_of_business,
                'bookings', booking,
                'room_nights', trunc(room_nights),
                'revenue_booked_idr', trunc(revenue_booked)::text
            ) ORDER BY source_of_business NULLS LAST
        ) AS data
    FROM agregat
    WHERE NOT baris_total
)
SELECT
    h.property,
    h.booking_date AS business_date,
    jsonb_build_object(
        'source', 'VHP via Supabase',
        'period_start', h.booking_date,
        'period_end', h.booking_date,
        'updated_at', p.last_loaded_at,
        'is_complete', false,
        'data', k.data
    ) AS pick_up_pilot
FROM harian h
CROSS JOIN pemuatan p
CROSS JOIN agregat t
CROSS JOIN kanal k
WHERE (SELECT count(*) FROM harian) = 1
  AND t.baris_total
  AND p.last_loaded_at = h.last_loaded_at
  AND t.booking = h.booking
  AND t.room_nights = h.room_nights
  AND t.revenue_booked = h.revenue_booked
  AND k.metrik_valid
  AND k.booking = t.booking
  AND k.room_nights = t.room_nights
  AND k.revenue_booked = t.revenue_booked;

REVOKE ALL ON public.ai_office_sales_uluwatu_pickup_pilot
    FROM PUBLIC, anon, authenticated, service_role, ai_office_uluwatu_reader;
GRANT SELECT ON public.ai_office_sales_uluwatu_pickup_pilot
    TO ai_office_uluwatu_reader;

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
