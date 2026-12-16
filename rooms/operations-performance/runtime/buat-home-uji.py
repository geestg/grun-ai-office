"""Buat home Hermes UJI untuk ruang Operations dari profile.example.yaml (tanpa menyalin home live).

    python3 -I buat-home-uji.py <home-baru> <port-rust> <port-web> [--room operations-performance]
        [--live-config <config.yaml live>]

Isi home: config.yaml dan SOUL.md, mode 700/600. Token ruang = acak (secrets.token_urlsafe), tidak
dicetak. Tidak ada .env, kunci model, state.db, atau berkas lain dari home Operations/Sales live.
--live-config hanya dibaca untuk menolak port yang sama dengan runtime live (nilai port saja).
"""
import argparse
import json
import os
from pathlib import Path
import re
import secrets
import sys

RUNTIME = Path(__file__).resolve().parent
ROOM_DIR = RUNTIME.parent
REPO = ROOM_DIR.parent.parent


def live_ports(path):
    # Baca port saja dengan regex: tidak memuat token atau isi lain ke struktur data.
    text = path.read_text()
    ports = {int(m) for m in re.findall(r'GRUN_HERMES_RUST_URL"?\s*:\s*"?http://127\.0\.0\.1:(\d+)', text)}
    ports |= {int(m) for m in re.findall(r'(?m)^\s*"?port"?\s*:\s*(\d+)', text)}
    return ports


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("home", type=Path)
    ap.add_argument("rust_port", type=int)
    ap.add_argument("web_port", type=int)
    ap.add_argument("--room", default="operations-performance")
    ap.add_argument("--live-config", type=Path)
    a = ap.parse_args()
    home = a.home.resolve()
    if home.name == "sales-marketing" or home.is_relative_to(REPO):
        sys.exit("home uji tidak boleh bernama sales-marketing atau berada di dalam checkout")
    if home.exists() and any(home.iterdir()):
        sys.exit("home uji harus baru atau kosong")
    if a.rust_port == a.web_port:
        sys.exit("port Rust dan web harus berbeda")
    if a.live_config and {a.rust_port, a.web_port} & live_ports(a.live_config):
        sys.exit("port uji sama dengan port runtime live")

    info = json.loads((ROOM_DIR / "profile.example.yaml").read_text())
    shared = json.loads((REPO / "hermes/config.example.yaml").read_text())
    cfg = {
        "model": shared["model"],
        "agent": {"reasoning_effort": "none"},
        "webapp": {"enabled": True, "host": "127.0.0.1", "port": a.web_port},
        "platform_toolsets": {p: ["grun_reports"] for p in ("cli", "api_server", "webapp")},
        "mcp_servers": {"grun_reports": {
            "command": "/usr/bin/python3",
            "args": [str(REPO / "hermes/report_mcp.py")],
            "env": {"GRUN_HERMES_ROOM": a.room,
                    "GRUN_HERMES_ROOM_TOKEN": secrets.token_urlsafe(36),
                    "GRUN_HERMES_RUST_URL": f"http://127.0.0.1:{a.rust_port}"},
        }},
    }
    for key, value in info.get("hermes_config", {}).items():  # agent.disabled_toolsets, tools.tool_search
        cfg.setdefault(key, {}).update(value)

    os.umask(0o077)
    home.mkdir(parents=True, exist_ok=True)
    home.chmod(0o700)
    for name, content in (("config.yaml", json.dumps(cfg, ensure_ascii=False, indent=2) + "\n"),
                          ("SOUL.md", f"# {info['label']}\n\n{info['soul']}\n")):
        with (home / name).open("x", encoding="utf-8") as f:
            f.write(content)
        (home / name).chmod(0o600)
    print(f"home uji dibuat: room={a.room} rust={a.rust_port} web={a.web_port}")


if __name__ == "__main__":
    main()
