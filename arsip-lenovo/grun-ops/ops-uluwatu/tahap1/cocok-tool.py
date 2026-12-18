"""Cocokkan satu giliran chat Operations dengan fixture Rust (baca saja, token disunting).

Pemakaian: python3 -I cocok-tool.py HH:MM   -> sesi Operations terbaru yang dimulai sejak HH:MM
"""
import datetime as dt
import json
import re
import sqlite3
import sys
from pathlib import Path

S = Path.home() / ".local/share/grun-hermes"
FIX = json.loads((Path.home() / "src/grun-ai-office/backend/fixtures/hermes-operations-report.json").read_text())
SECRET = re.compile(r"(sk-[A-Za-z0-9_-]{8,}|Bearer\s+\S+|[A-Za-z0-9_-]{40,})")
DELEG = re.compile(r"delegat|handoff|subagent|kanban|spawn|send_message", re.I)


def red(t):
    return SECRET.sub("[REDACTED]", str(t or ""))


def hm(ts):
    return dt.datetime.fromtimestamp(float(ts)).strftime("%H:%M:%S.%f")[:-3]


def db(room):
    c = sqlite3.connect(f"file:{S / room / 'state.db'}?mode=ro", uri=True)
    c.row_factory = sqlite3.Row
    return c


hh, mm = sys.argv[1].split(":")
since = dt.datetime.now().replace(hour=int(hh), minute=int(mm), second=0, microsecond=0).timestamp()
ops = db("operations-performance")
ses = ops.execute("select * from sessions where started_at>=? order by started_at desc", (since,)).fetchall()
if not ses:
    sys.exit("Tidak ada sesi Operations sejak " + sys.argv[1])
s = ses[0]
print(f"Sesi {s['id'][:18]}… profile={s['profile_name']} model={s['model']} billing={s['billing_provider']}"
      f" judul={red(s['title'])!r} parent={s['parent_session_id']} pesan={s['message_count']}"
      f" tool_calls={s['tool_call_count']} api_calls={s['api_call_count']}")
msgs = ops.execute("select * from messages where session_id=? order by id", (s["id"],)).fetchall()
t_user = t_end = None
tools, deleg, answer, results = [], [], "", []
for m in msgs:
    if m["role"] == "user":
        t_user = m["timestamp"]
        print(f"[{hm(m['timestamp'])}] user: {red(m['content'])}")
    if m["tool_calls"]:
        for c in json.loads(m["tool_calls"]):
            f = c.get("function", c)
            name, args = f.get("name"), red(f.get("arguments"))
            tools.append(name)
            if name == "tool_call":  # pembungkus tool_search: buka panggilan di dalamnya
                for inner in json.loads(f.get("arguments") or "{}").get("calls", []):
                    tools.append(inner.get("name"))
                    print(f"[{hm(m['timestamp'])}] CALL tool_call -> {inner.get('name')} args={red(json.dumps(inner.get('arguments')))}")
            else:
                print(f"[{hm(m['timestamp'])}] CALL {name} args={args}")
    if m["role"] == "tool":
        body = red(m["content"])
        if m["tool_name"] and "read_room_report" in m["tool_name"]:
            mt = re.search(r'\{"result":\s*"(.*)"\}', body, re.S)
            try:
                rep = json.loads(json.loads('"' + mt.group(1) + '"')) if mt else None
            except ValueError:
                rep = None
            if rep:
                cmp = {k: rep.get(k) == v for k, v in FIX.items()}
                results.append(all(cmp.values()))
                print(f"[{hm(m['timestamp'])}] RESULT {m['tool_name']}: room={rep.get('room')} cocok-fixture={cmp}"
                      " -> Rust HTTP 2xx (report_mcp hanya mengembalikan isi bila urlopen sukses dan room sama)")
            else:
                results.append(False)
                print(f"[{hm(m['timestamp'])}] RESULT {m['tool_name']}: GALAT/tidak terurai: {body[:200]}")
        else:
            print(f"[{hm(m['timestamp'])}] RESULT {m['tool_name']}: {body[:160]}")
    if m["role"] == "assistant" and m["content"]:
        answer, t_end = m["content"], m["timestamp"]
deleg = [t for t in tools if t and DELEG.search(t)]
children = ops.execute("select count(*) from sessions where parent_session_id=?", (s["id"],)).fetchone()[0]
print(f"Jawaban: {red(answer)}")
if t_user and t_end:
    print(f"Durasi state.db (user -> jawaban akhir): {float(t_end) - float(t_user):.1f}s")
low = answer.lower()
print("Cek jawaban: prioritas 'kesiapan kamar' =", "kesiapan kamar" in low,
      "| sumber 'fixture sintetis' =", "fixture sintetis" in low,
      "| label sintetis =", "sintetis" in low)
print("Tool dipilih:", tools or "TIDAK ADA (dijawab tanpa tool)", "| hasil cocok fixture:", results)
print("Delegasi/handoff:", deleg or "tidak ada", "| sesi anak:", children)
sales = db("sales-marketing").execute("select count(*) from sessions").fetchone()[0]
print("Sesi di home sales-marketing:", sales)

# Baris agent.log/gateway untuk rentang giliran ini
if t_user:
    lo = dt.datetime.fromtimestamp(float(t_user) - 2).strftime("%Y-%m-%d %H:%M:%S")
    hi = dt.datetime.fromtimestamp(float(t_end or t_user) + 3).strftime("%Y-%m-%d %H:%M:%S")
    for line in (S / "operations-performance/logs/agent.log").read_text(errors="replace").splitlines():
        if lo <= line[:19] <= hi and re.search(r"API call #|tool_executor|response ready|Turn ended|turn_context|ERROR|delegat", line):
            line = re.sub(r"(session|chat)=\S+", r"\1=[REDACTED]", red(line))
            print("  log:", re.sub(r"user=h:\S+", "user=[REDACTED]", line)[:230])
