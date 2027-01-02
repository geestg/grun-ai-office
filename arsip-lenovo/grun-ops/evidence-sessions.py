"""Ringkas sesi Hermes dari state.db kedua ruang (baca saja). Token panjang disunting.

Pemakaian: python3 ~/grun-ops/evidence-sessions.py [--since HH:MM] [--full]
"""
import datetime as dt
import json
import re
import sqlite3
import sys
from pathlib import Path

STATE = Path.home() / ".local/share/grun-hermes"
ROOMS = ("operations-performance", "sales-marketing")
SECRET = re.compile(r"(sk-[A-Za-z0-9_-]{8,}|Bearer\s+\S+|[A-Za-z0-9_-]{40,})")


def red(text, limit):
    if text is None:
        return ""
    text = SECRET.sub("[REDACTED]", str(text))
    return text if limit is None or len(text) <= limit else text[:limit] + "…"


def ts(value):
    if value in (None, ""):
        return "-"
    try:
        return dt.datetime.fromtimestamp(float(value)).strftime("%H:%M:%S")
    except (TypeError, ValueError):
        return str(value)


def main():
    full = "--full" in sys.argv
    since = None
    if "--since" in sys.argv:
        hh, mm = sys.argv[sys.argv.index("--since") + 1].split(":")
        since = dt.datetime.now().replace(hour=int(hh), minute=int(mm), second=0).timestamp()
    limit = None if full else 400
    for room in ROOMS:
        db = sqlite3.connect(f"file:{STATE / room / 'state.db'}?mode=ro", uri=True)
        db.row_factory = sqlite3.Row
        rows = db.execute("select * from sessions order by started_at").fetchall()
        print(f"===== {room}: {len(rows)} sesi")
        for s in rows:
            if since and (s["started_at"] or 0) < since:
                continue
            msgs = db.execute("select * from messages where session_id=? order by id", (s["id"],)).fetchall()
            print(f"--- sesi {s['id']} source={s['source']} profile={s['profile_name']} model={s['model']}"
                  f" billing={s['billing_provider']} title={red(s['title'], 80)!r}")
            print(f"    mulai {ts(s['started_at'])} aktivitas-terakhir {ts(s['last_activity_at'])}"
                  f" pesan={s['message_count']} tool_calls={s['tool_call_count']} api_calls={s['api_call_count']}"
                  f" tokens in/out={s['input_tokens']}/{s['output_tokens']} tool_names={s['tool_names']}"
                  f" archived={s['archived']} hidden={s['hidden']}")
            prev = None
            for m in msgs:
                t = m["timestamp"]
                gap = f"+{float(t) - float(prev):.1f}s" if prev and t else ""
                prev = t or prev
                line = f"    [{ts(t)} {gap:>8}] {m['role']:<9}"
                if m["tool_calls"]:
                    try:
                        calls = json.loads(m["tool_calls"])
                        line += " CALL " + "; ".join(
                            f"{c.get('function', c).get('name')}({red(c.get('function', c).get('arguments'), 200)})"
                            for c in calls)
                    except (ValueError, AttributeError):
                        line += " CALL " + red(m["tool_calls"], 200)
                if m["tool_name"]:
                    line += f" tool={m['tool_name']}"
                if m["finish_reason"]:
                    line += f" finish={m['finish_reason']}"
                content = red(m["content"], limit).replace("\n", " ⏎ ")
                print(line + (f" | {content}" if content else ""))
        db.close()


if __name__ == "__main__":
    main()
