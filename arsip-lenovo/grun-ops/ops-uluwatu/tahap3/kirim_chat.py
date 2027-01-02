"""Kirim satu chat uji ke gateway Operations (127.0.0.1:9121) lewat jalur webapp browser.

Urutan sama dengan browser: tiket peluncuran (dari `hermes webapp --no-open --skip-build`,
ditangkap di memori, tidak pernah dicetak/ditulis) -> POST /webapp/window-session ->
POST /api/webapp/socket-ticket -> WS /api/ws?native_dial=browser -> session.create
{request_id, source:"gui", profile:"default"} (bentuk kanonik dari
apps/desktop/src/api/canonical-protocol.ts prepareCreate) -> prompt.submit -> tunggu message.complete.

Pemakaian (dengan python venv Hermes):
  ~/src/hermes-agent/.venv/bin/python -I kirim_chat.py "teks pesan"
Mencetak hanya: session id, status, durasi. Tiket/token tidak pernah dicetak.

Opsional (T2): KIRIM_CHAT_EVENT_LOG=<file> menulis ringkasan setiap frame WebSocket yang diterima
(mode 600): method, type, dan untuk event tool.* hanya name, tool_id, dan NAMA kunci payload (tanpa nilai).
Juga mencatat config.get focus (tool_progress efektif proses gateway). Tanpa env ini perilaku sama.
"""
import asyncio
import json
import os
import re
import secrets
import subprocess
import uuid
import sys
import time

import httpx
import websockets

BASE = "http://127.0.0.1:9121"
HOME = os.path.expanduser("~")
OPS_HOME = f"{HOME}/.local/share/grun-hermes/operations-performance"
EVENT_LOG = os.environ.get("KIRIM_CHAT_EVENT_LOG")
_events = []


def rekam(msg, waktu=None):
    """Ringkas satu frame tanpa nilai payload (kecuali status/name/tool_id/type)."""
    if not EVENT_LOG:
        return
    p = msg.get("params") or {}
    pl = p.get("payload") if isinstance(p.get("payload"), dict) else {}
    row = {"t": round(waktu if waktu is not None else time.time(), 3), "method": msg.get("method"),
           "id": msg.get("id"), "type": p.get("type")}
    if str(p.get("type") or "").startswith(("tool.", "subagent.tool")):
        row.update(name=pl.get("name"), tool_id=pl.get("tool_id"), payload_keys=sorted(pl))
    elif p.get("type") == "message.complete":
        row.update(status=pl.get("status"))
    _events.append(row)


def tulis_event(extra):
    if not EVENT_LOG:
        return
    fd = os.open(EVENT_LOG, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "w") as f:
        json.dump({**extra, "events": _events}, f, indent=1)


LAUNCH = re.compile(r"http://127\.0\.0\.1:9121/webapp/launch#ticket=([A-Za-z0-9_-]+)")


def launch_ticket():
    cmd = (f'. "{HOME}/grun-ops/env.sh"; '
           "unset OPENAI_API_KEY OPENAI_BASE_URL OPENAI_API_BASE OLLAMA_API_KEY OLLAMA_HOST LOCAL_LLM_URL; "
           f'cd "{HOME}/src/hermes-agent"; '
           f'HERMES_HOME="{OPS_HOME}" .venv/bin/hermes webapp --no-open --skip-build')
    out = subprocess.run(["bash", "-c", cmd], capture_output=True, text=True, timeout=60)
    m = LAUNCH.search(out.stdout + out.stderr)
    if not m:
        raise SystemExit(f"gagal menerbitkan tiket (exit {out.returncode}); keluaran tidak dicetak")
    return m.group(1)


async def main(text):
    ticket = launch_ticket()
    async with httpx.AsyncClient(base_url=BASE, timeout=30) as h:
        r = await h.post("/webapp/window-session",
                         headers={"Origin": BASE, "X-Hermes-Window-Ticket": ticket})
        del ticket
        if r.status_code != 200:
            raise SystemExit(f"window-session HTTP {r.status_code}")
        token = r.json()["token"]
        r = await h.post("/api/webapp/socket-ticket", params={"socket": "gateway", "profile": "default"},
                         headers={"Origin": BASE, "X-Hermes-Session-Token": token})
        del token
        if r.status_code != 200:
            raise SystemExit(f"socket-ticket HTTP {r.status_code}")
        sticket = r.json()["ticket"]
    async with websockets.connect(
            "ws://127.0.0.1:9121/api/ws?native_dial=browser",
            subprotocols=["hermes-gateway-v1", f"hermes-gateway-ticket.{sticket}"],
            origin=BASE, max_size=None) as ws:
        del sticket
        nid = 0
        pending = {}

        async def rpc(method, **params):
            nonlocal nid
            nid += 1
            await ws.send(json.dumps({"jsonrpc": "2.0", "id": nid, "method": method, "params": params}))
            my = nid
            while True:
                msg = json.loads(await ws.recv())
                rekam(msg)
                if msg.get("id") == my:
                    if "error" in msg:
                        raise SystemExit(f"{method} error: {json.dumps(msg['error'])[:300]}")
                    return msg.get("result")
                pending.setdefault("events", []).append(msg)

        fokus = None
        res = await rpc("session.create", request_id=str(uuid.uuid4()), source="gui", profile="default")
        res = res or {}
        sid = res.get("stored_session_id") or res.get("session_id")
        live = res.get("session_id", sid)
        if EVENT_LOG:
            try:
                fokus = await rpc("config.get", key="focus", profile="default", session_id=live)
            except SystemExit as e:
                fokus = {"error": str(e)[:200]}
        t0 = time.time()
        res = await rpc("prompt.submit", session_id=live, profile="default", text=text,
                        submission_id=str(uuid.uuid4()))
        adm = (res or {}).get("admission_id")
        status = None
        for msg in pending.get("events", []):
            p = msg.get("params") or {}
            if p.get("type") == "message.complete":
                status = (p.get("payload") or {}).get("status", "complete")
        deadline = time.time() + 300
        while status is None and time.time() < deadline:
            msg = json.loads(await asyncio.wait_for(ws.recv(), timeout=deadline - time.time()))
            rekam(msg)
            p = msg.get("params") or {}
            if msg.get("method") == "event" and p.get("type") == "message.complete":
                pl = p.get("payload") or {}
                if not adm or pl.get("admission_id") in (None, adm):
                    status = pl.get("status", "complete")
        tulis_event({"config_get_focus": fokus, "stored_session_id": sid, "t0": round(t0, 3)})
        print(json.dumps({"stored_session_id": sid, "status": status,
                          "durasi_klien_s": round(time.time() - t0, 2)}))


if __name__ == "__main__":
    asyncio.run(main(sys.argv[1]))
