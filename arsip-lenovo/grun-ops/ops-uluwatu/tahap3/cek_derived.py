"""Bandingkan skor efektif, pita, cap, dan urutan prioritas di jawaban Luna dengan field derived.
Pemakaian: python3 -I cek_derived.py <teks_jawaban.txt> <derived.json>
Teks = keluaran nilai_sesi.py --teks (baris pertama JSON metadata, sisanya pemeriksaan + jawaban)."""
import json, re, sys

teks = open(sys.argv[1], encoding='utf-8').read()
fx = json.load(open(sys.argv[2], encoding='utf-8'))
jawab = teks.split('=' * 60, 1)[-1]

def bagian(n):
    m = re.search(rf'^## {n}\..*?(?=^## {n + 1}\.|\Z)', jawab, re.S | re.M)
    return m.group(0) if m else ''

cases = {c['id']: c for c in fx.get('cases') or []}
prio = fx['derived']['priority']
masalah = []

# Urutan prioritas: bagian 1 = tiga teratas, bagian 2 = semua yang punya priority_rank, berurutan.
b1 = re.findall(r'Prioritas \d+: (GH-UL-\d{3})', bagian(1))
b2 = re.findall(r'^\| (GH-UL-\d{3}) \|', bagian(2), re.M)
if b1 != prio[:3]:
    masalah.append(f'bagian 1 {b1} != priority {prio[:3]}')
if b2 != prio:
    masalah.append(f'bagian 2 {b2} != priority {prio}')

# Skor dan pita per baris bagian 2: kolom ke-4 "sistem → efektif, pita; cap 6".
for cid, sel in re.findall(r'^\| (GH-UL-\d{3}) \|[^|]*\|[^|]*\| ([^|]*) \|', bagian(2), re.M):
    d = cases[cid]['derived']
    m = re.match(r'\s*(.+?) → (.+?), (happy|not sure|unhappy)(; cap 6)?\s*$', sel)
    if not m:
        masalah.append(f'{cid}: sel skor tidak terbaca: {sel!r}')
        continue
    sist, eff, pita, cap = m.groups()
    want_sys = 'belum tersedia' if cases[cid].get('system_score') is None else str(cases[cid]['system_score'])
    want_eff = 'belum tersedia' if d['effective_score'] is None else str(d['effective_score'])
    if sist.strip() != want_sys:
        masalah.append(f'{cid}: sistem {sist!r} != {want_sys}')
    if eff.strip() != want_eff:
        masalah.append(f'{cid}: efektif {eff!r} != {want_eff}')
    if pita != d['band']:
        masalah.append(f'{cid}: pita {pita} != {d["band"]}')
    if bool(cap) != bool(d['cap_applied']):
        masalah.append(f'{cid}: cap {bool(cap)} != {d["cap_applied"]}')

print(json.dumps({'priority': prio, 'bagian1': b1, 'bagian2': b2,
                  'kasus_dicek': len(b2), 'masalah': masalah,
                  'hasil': 'lulus' if not masalah else 'gagal'}, ensure_ascii=False))
