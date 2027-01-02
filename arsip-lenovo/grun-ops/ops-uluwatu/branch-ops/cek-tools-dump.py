"""Bukti dari gateway: nama tool yang benar-benar dikirim ke model, per sesi, dari request_dump_*.json
(HERMES_DUMP_REQUESTS=1). Hanya mencetak nama tool, jumlah, dan waktu; tidak mencetak pesan, prompt, atau header."""
import json, sys, datetime as dt
from pathlib import Path
home = Path.home()/".local/share/grun-hermes/operations-performance"
since = dt.datetime.fromisoformat(sys.argv[1]) if len(sys.argv) > 1 else dt.datetime(2026,12,14,11,18)
FORBID = {"read_terminal","close_terminal","focus_pane","manage_catalog","desktop_project","desktop_preview","drive_preview",
          "annotate_preview","read_window_below","react_to_message","gui_tour","show_tip","set_theme","terminal","execute_code",
          "read_file","write_file","patch","search_files","process","tool_search","tool_describe","tool_call"}
rows = []
for f in sorted(home.rglob("request_dump_*.json")):
    if dt.datetime.fromtimestamp(f.stat().st_mtime) < since: continue
    d = json.loads(f.read_text()); body = d.get("request", {}).get("body", {})
    if isinstance(body, str):
        try: body = json.loads(body)
        except ValueError: body = {}
    names = sorted({(t.get("function") or t).get("name") for t in (body.get("tools") or []) if isinstance(t, dict)})
    rows.append((d.get("timestamp","")[:19], str(d.get("session_id",""))[:22], names))
print(f"{len(rows)} request dump sejak {since:%H:%M}")
for ts, sid, names in rows:
    bad = sorted(set(names) & FORBID)
    print(f"{ts} sesi {sid}… tools({len(names)})={names} | terlarang={bad or 'tidak ada'}")
