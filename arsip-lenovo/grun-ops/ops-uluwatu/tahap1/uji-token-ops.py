"""Uji token dari sisi Operations saja (baca saja). Token dibaca dari config.yaml Operations; tidak dicetak.
Tidak membaca token, home, atau state Sales."""
import json, re, urllib.request, urllib.error, datetime as dt
from pathlib import Path
home = Path.home() / ".local/share/grun-hermes/operations-performance"
m = re.search(r'"GRUN_HERMES_ROOM_TOKEN":\s*"([^"]+)"', (home / "config.yaml").read_text())
ops = m.group(1) if m else None
print("token Ops ditemukan:", bool(ops))
print(dt.datetime.now().strftime("%Y-%m-%d %H:%M:%S"), "WITA")
for who, tok, room in [("Ops", ops, "operations-performance"), ("Ops", ops, "sales-marketing"), ("none", None, "operations-performance")]:
    req = urllib.request.Request(f"http://127.0.0.1:3001/api/hermes/rooms/{room}/report")
    if tok: req.add_header("Authorization", "Bearer " + tok)
    try:
        with urllib.request.urlopen(req, timeout=10) as r: code, body = r.status, r.read()
    except urllib.error.HTTPError as e: code, body = e.code, e.read()
    try:
        b = json.loads(body)
        summ = {k: str(v)[:90] for k, v in b.items()} if room == "operations-performance" else ("ditolak" if code == 401 else f"BODY DIABAIKAN ({len(body)} B)")
    except ValueError: summ = f"non-JSON {len(body)} B"
    print(f"{who:<5} -> {room:<24} {code}  {summ}")
