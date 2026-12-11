"""Prepare two isolated local Hermes homes and matching Rust room tokens."""
import argparse
import json
import os
from pathlib import Path
import secrets
import shutil
import sys

REPO = Path(__file__).resolve().parent.parent
ROOMS = {"sales-marketing": "GRUN_HERMES_SALES_TOKEN",
         "operations-performance": "GRUN_HERMES_OPERATIONS_TOKEN"}


def write_new(path, content):
    with path.open("x", encoding="utf-8") as handle:
        handle.write(content)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("state", type=Path, help="New private directory outside the checkout")
    args = parser.parse_args()
    state = args.state.resolve()
    if state.is_relative_to(REPO):
        parser.error("Use a state directory outside the checkout.")
    os.umask(0o077)
    state.mkdir(parents=True)
    shared = json.loads((REPO / "hermes/config.example.yaml").read_text())
    rust = []
    for room, variable in ROOMS.items():
        info = json.loads((REPO / "rooms" / room / "profile.example.yaml").read_text())
        home = state / room
        home.mkdir()
        token = secrets.token_urlsafe(36)
        rust.append(f"{variable}={token}")
        cfg = {
            "model": {"provider": "custom", "default": shared["model"], "base_url": shared["ollama_url"],
                      "ollama_num_ctx": shared["ollama_num_ctx"]},
            "webapp": {"enabled": True, "host": "127.0.0.1", "port": info["webapp_port"]},
            "platform_toolsets": {p: ["grun_reports"] for p in ("cli", "api_server", "webapp")},
            "mcp_servers": {"grun_reports": {
                "command": sys.executable,
                "args": [str(REPO / "hermes/report_mcp.py")],
                "env": {"GRUN_HERMES_ROOM": room, "GRUN_HERMES_ROOM_TOKEN": token,
                        "GRUN_HERMES_RUST_URL": shared["rust_url"]},
            }},
        }
        if room == "sales-marketing":
            plugin = "grun-report-evidence"
            shutil.copytree(REPO / "hermes/plugins" / plugin, home / "plugins" / plugin,
                            ignore=shutil.ignore_patterns("__pycache__"))
            cfg["plugins"] = {"enabled": [plugin]}
            cfg["tools"] = {"tool_search": {"enabled": "off"}}
        write_new(home / "config.yaml", json.dumps(cfg, ensure_ascii=False, indent=2) + "\n")
        write_new(home / "SOUL.md", f"# {info['label']}\n\n{info['soul']}\n")
    write_new(state / "rust.env", "\n".join(rust) + "\n")
    print(state)


if __name__ == "__main__":
    main()
