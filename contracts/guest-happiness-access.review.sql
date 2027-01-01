-- Rancangan untuk ditinjau pemilik proses Operations di Issue #10. BELUM DIJALANKAN.
-- Satu view agregat untuk pilihan Guest Happiness di Guest Analytics, bentuknya guest-happiness-v1.schema.json.
-- Nama tamu, nomor kamar, dan teks ulasan tidak dibaca. Kategori di luar daftar di bawah digabung ke "Lainnya", supaya
-- isian bebas yang memuat nama atau nomor kamar tidak pernah keluar.
-- [KONFIRMASI] Nama kolom `review.platform` dan `glitch_submissions.category` perlu dipastikan pemilik database.

BEGIN;

CREATE VIEW public.ai_office_guest_happiness_v1 WITH (security_barrier = true) AS
WITH batas AS (
    -- Enam bulan penuh sampai kemarin untuk ulasan dan check-out, 30 hari terakhir untuk masalah berulang.
    SELECT
        (now() AT TIME ZONE 'Asia/Makassar')::date - 1 AS sampai,
        (date_trunc('month', (now() AT TIME ZONE 'Asia/Makassar')::date - 1) - interval '5 months')::date AS sejak
),
nama (kode, property) AS (
    VALUES ('uluwatu', 'GRÜN Uluwatu'), ('canggu', 'GRÜN Canggu'), ('ubud', 'GRÜN Ubud')
),
kategori (kunci, label) AS (
    -- [KEPUTUSAN H7] Daftar kategori yang boleh tampil.
    VALUES ('hot water', 'Air panas'), ('noise', 'Kebisingan'), ('ac', 'AC'), ('cleanliness', 'Kebersihan kamar'), ('wifi', 'Wi-Fi')
),
ulasan AS (
    SELECT
        u.property AS kode,
        to_char(u.created_at_platform AT TIME ZONE 'Asia/Makassar', 'YYYY-MM') AS bulan,
        coalesce(nullif(trim(u.platform), ''), 'Belum tercatat') AS platform,
        u.score * 10.0 / nullif(u.scale, 0) AS skor,
        u.has_reply
    FROM public.review u
    CROSS JOIN batas b
    WHERE u.venue_kind = 'stay' AND (u.created_at_platform AT TIME ZONE 'Asia/Makassar')::date BETWEEN b.sejak AND b.sampai
),
checkout AS (
    SELECT c.property AS kode, c.sentiment AS skor
    FROM public.checkout_capture c
    CROSS JOIN batas b
    WHERE (c.closed_at AT TIME ZONE 'Asia/Makassar')::date BETWEEN b.sejak AND b.sampai
),
masalah AS (
    SELECT
        g.property AS kode,
        coalesce(k.label, 'Lainnya') AS kategori,
        count(*) FILTER (WHERE h.hari > b.sampai - 30) AS cases,
        count(*) FILTER (WHERE h.hari <= b.sampai - 30) AS earlier,
        count(*) FILTER (WHERE h.hari > b.sampai - 30 AND g.resolved_at IS NULL AND g.status <> 'DONE') AS terbuka
    FROM public.glitch_submissions g
    CROSS JOIN batas b
    CROSS JOIN LATERAL (SELECT (g.created_at AT TIME ZONE 'Asia/Makassar')::date AS hari) h
    LEFT JOIN kategori k ON k.kunci = lower(trim(g.category))
    WHERE g.status <> 'ARCHIVED' AND h.hari > b.sampai - 60 AND h.hari <= b.sampai
    GROUP BY 1, 2
)
SELECT
    'Supabase Operations'::text AS source,
    n.property,
    b.sejak AS since,
    b.sampai AS as_of,
    (SELECT count(*) FROM checkout c WHERE c.kode = n.kode) AS checkouts,
    (SELECT jsonb_agg(jsonb_build_object(
        'month', m.bulan, 'reviews', m.reviews, 'scored', m.scored, 'score_sum', m.score_sum, 'low', m.low, 'unanswered_low', m.unanswered_low
    ) ORDER BY m.bulan) FROM (
        SELECT
            to_char(d.awal, 'YYYY-MM') AS bulan,
            count(u.kode) AS reviews,
            count(u.skor) AS scored,
            round(coalesce(sum(u.skor), 0), 1) AS score_sum,
            count(*) FILTER (WHERE u.skor <= 6) AS low,
            count(*) FILTER (WHERE u.skor <= 6 AND NOT u.has_reply) AS unanswered_low
        FROM generate_series(b.sejak, b.sampai, interval '1 month') AS d (awal)
        LEFT JOIN ulasan u ON u.kode = n.kode AND u.bulan = to_char(d.awal, 'YYYY-MM')
        GROUP BY d.awal
    ) m) AS months,
    (SELECT coalesce(jsonb_agg(jsonb_build_object('label', p.platform, 'reviews', p.reviews, 'scored', p.scored, 'score_sum', p.score_sum) ORDER BY p.reviews DESC, p.platform), '[]') FROM (
        SELECT platform, count(*) AS reviews, count(skor) AS scored, round(coalesce(sum(skor), 0), 1) AS score_sum
        FROM ulasan u WHERE u.kode = n.kode GROUP BY platform
    ) p) AS platforms,
    (SELECT jsonb_agg(jsonb_build_object('label', s.label, 'count', (
        SELECT count(*) FROM ulasan u WHERE u.kode = n.kode AND u.skor > s.di_atas AND u.skor <= s.sampai
    )) ORDER BY s.sampai DESC) FROM (VALUES ('10', 9, 10), ('9', 8, 9), ('8', 7, 8), ('7', 6, 7), ('6 ke bawah', -1, 6)) AS s (label, di_atas, sampai)) AS scores,
    -- [KEPUTUSAN H1, H2] Pita skor dan asalnya mengikuti keputusan Issue #10.
    (SELECT jsonb_agg(jsonb_build_object('label', s.label, 'count', (
        SELECT count(*) FROM checkout c WHERE c.kode = n.kode AND c.skor > s.di_atas AND c.skor <= s.sampai
    )) ORDER BY s.sampai DESC) FROM (VALUES ('Puas', 8, 10), ('Netral', 6, 8), ('Tidak puas', -1, 6)) AS s (label, di_atas, sampai)) AS sentiment,
    (SELECT coalesce(jsonb_agg(jsonb_build_object('category', g.kategori, 'cases', g.cases, 'earlier', g.earlier, 'open', g.terbuka) ORDER BY g.cases DESC, g.kategori), '[]') FROM masalah g WHERE g.kode = n.kode) AS issues
FROM nama n
CROSS JOIN batas b;

-- Hanya role pembaca aplikasi yang boleh membaca view. Tabel sumber tetap tertutup baginya.
REVOKE ALL ON public.ai_office_guest_happiness_v1 FROM PUBLIC, anon, authenticated, service_role, ai_office_uluwatu_reader;
GRANT SELECT ON public.ai_office_guest_happiness_v1 TO ai_office_uluwatu_reader;

COMMIT;

-- Membatalkan, tanpa menyentuh tabel sumber:
-- DROP VIEW public.ai_office_guest_happiness_v1;
