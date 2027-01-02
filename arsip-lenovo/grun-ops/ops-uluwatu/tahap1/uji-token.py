"""Uji token ruang ke Rust (baca saja). Token dibaca dari config.yaml profil; tidak pernah dicetak."""
import json, re, urllib.request, urllib.error, datetime as dt
from pathlib import Path
S = Path.home() / ".local/share/grun-hermes"
def tok(room):
    m = re.search(r'"GRUN_HERMES_ROOM_TOKEN":\s*"([^"]+)"', (S / room / "config.yaml").read_text())
    return m.group(1) if m else None
rust = dict(l.split("=", 1) for l in (S / "rust.env").read_text().split() if "=" in l)
T = {"Ops": tok("operations-performance"), "Sales": tok("sales-marketing"), "none": None}
print("token Ops cocok rust.env:", T["Ops"] == rust.get("GRUN_HERMES_OPERATIONS_TOKEN").strip('"'),
      "| token Sales cocok rust.env:", T["Sales"] == rust.get("GRUN_HERMES_SALES_TOKEN").strip('"'),
      "| token beda:", T["Ops"] != T["Sales"])
print(dt.datetime.now().strftime("%Y-%m-%d %H:%M:%S"), "WITA")
for who, room in [("Ops","operations-performance"),("Sales","sales-marketing"),("Ops","sales-marketing"),
                  ("Sales","operations-performance"),("none","operations-performance"),("none","sales-marketing")]:
    req = urllib.request.Request(f"http://127.0.0.1:3001/api/hermes/rooms/{room}/report")
    if T[who]: req.add_header("Authorization", "Bearer " + T[who])
    try:
        with urllib.request.urlopen(req, timeout=10) as r: code, body = r.status, r.read()
    except urllib.error.HTTPError as e: code, body = e.code, e.read()
    try:
        b = json.loads(body); summ = {k: (str(v)[:90]) for k, v in b.items()}
    except ValueError: summ = body[:90]
    print(f"{who:<5} -> {room:<24} {code}  {summ}")
