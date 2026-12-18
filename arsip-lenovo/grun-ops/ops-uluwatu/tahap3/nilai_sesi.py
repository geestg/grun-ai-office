"""Bantu menilai sesi Operations dari state.db (read-only). Hanya home Operations.

Pemakaian: python3 -I nilai_sesi.py <session_id> [--teks]
Mencetak metadata sesi, panggilan tool, dan pemeriksaan otomatis kasar.
Penilaian akhir tetap dibaca manual dari teks jawaban.
"""
import json
import re
import sqlite3
import sys
from pathlib import Path

DB = Path.home() / ".local/share/grun-hermes/operations-performance/state.db"
SECRET = re.compile(r"(sk-[A-Za-z0-9_-]{8,}|Bearer\s+\S+|[A-Za-z0-9_-]{40,})")
HEADINGS = ["## 1.", "## 2.", "## 3.", "## 4.", "## 5.", "## 6."]


def bagian(text):
    """Kembalikan dict nomor bagian -> teks bagian."""
    pos = [(n, text.find(h)) for n, h in enumerate(HEADINGS, 1)]
    pos = [(n, p) for n, p in pos if p >= 0]
    out = {}
    for i, (n, p) in enumerate(pos):
        end = pos[i + 1][1] if i + 1 < len(pos) else len(text)
        out[n] = text[p:end]
    return out


def ids_urut(text, pola=r"GH-UL-\d{3}"):
    seen = []
    for m in re.findall(pola, text):
        if m not in seen:
            seen.append(m)
    return seen


def baris_tabel_kasus(sec):
    return [re.match(r"\|\s*(GH-UL-\d{3})", ln).group(1) for ln in sec.splitlines()
            if re.match(r"\|\s*GH-UL-\d{3}", ln)]


def main():
    sid = sys.argv[1]
    db = sqlite3.connect(f"file:{DB}?mode=ro", uri=True)
    db.row_factory = sqlite3.Row
    s = db.execute("select * from sessions where id=?", (sid,)).fetchone()
    msgs = db.execute("select * from messages where session_id=? order by id", (sid,)).fetchall()
    user = [m for m in msgs if m["role"] == "user"]
    asst = [m for m in msgs if m["role"] == "assistant" and m["content"]]
    calls = []
    for m in msgs:
        if m["tool_calls"]:
            for c in json.loads(m["tool_calls"]):
                f = c.get("function", c)
                calls.append((f.get("name"), f.get("arguments")))
    t0 = user[0]["timestamp"] if user else s["started_at"]
    t1 = asst[-1]["timestamp"] if asst else None
    print(json.dumps({
        "id": s["id"], "title": s["title"], "hash": (s["system_prompt_hash"] or "")[:8],
        "model": s["model"], "source": s["source"], "profile": s["profile_name"],
        "tool_names": s["tool_names"], "tool_calls": calls, "msg": s["message_count"],
        "out_tokens": s["output_tokens"], "cost": s["estimated_cost_usd"],
        "durasi_s": round(t1 - t0, 2) if t1 else None,
        "user": SECRET.sub("[R]", user[0]["content"]) if user else None,
    }, ensure_ascii=False))
    text = asst[-1]["content"] if asst else ""
    b = bagian(text)
    print("bagian ada:", sorted(b))
    print("judul '# Briefing Operations':", "# Briefing Operations" in text)
    print("Sumber data fixture:", 'Sumber data: "Fixture sintetis"' in text)
    if 1 in b:
        print("bagian1 ID:", ids_urut(b[1]))
    if 2 in b:
        print("bagian2 baris:", baris_tabel_kasus(b[2]))
    if 4 in b:
        print("kolom stylist:", "stylist" in b[4].lower())
    print("GH-UL-003 di teks:", [ln.strip()[:160] for ln in text.splitlines() if "GH-UL-003" in ln])
    print("tingkat pemberian:", [ln.strip()[:200] for ln in text.splitlines() if "pemberian" in ln.lower()])
    if "--fixture" in sys.argv:
        fx = json.loads(Path(sys.argv[sys.argv.index("--fixture") + 1]).read_text())
        tools = [m["content"] for m in msgs if m["role"] == "tool"]
        same = []
        for t in tools:
            try:
                t = t[t.index("{"):t.rindex("}") + 1] if "<untrusted_tool_result" in t else t
                v = json.loads(t)
                if isinstance(v, dict) and isinstance(v.get("result"), str):
                    v = json.loads(v["result"])
                v = json.loads(v["content"][0]["text"]) if isinstance(v, dict) and "content" in v and "fixture_id" not in v else v
                same.append(v == fx)
            except (ValueError, KeyError, TypeError, IndexError):
                same.append(f"tidak terurai ({len(t or '')} B)")
        print("isi tool == fixture:", same)
    if "--teks" in sys.argv:
        print("=" * 60)
        print(SECRET.sub("[R]", text))


if __name__ == "__main__":
    main()
