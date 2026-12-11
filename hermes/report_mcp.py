"""Read one room's report from the GRÜN Rust service over MCP stdio."""
import json
import os
import sys
from urllib.error import HTTPError, URLError
from urllib.parse import urlsplit
from urllib.request import Request, urlopen

ROOMS = {"sales-marketing", "operations-performance"}


def read_report():
    room = os.environ.get("GRUN_HERMES_ROOM", "")
    token = os.environ.get("GRUN_HERMES_ROOM_TOKEN", "")
    endpoint = urlsplit(os.environ.get("GRUN_HERMES_RUST_URL", "http://127.0.0.1:3001"))
    if (room not in ROOMS or len(token) < 32 or endpoint.scheme != "http"
            or endpoint.hostname != "127.0.0.1" or endpoint.username or endpoint.password
            or endpoint.path not in ("", "/") or endpoint.query or endpoint.fragment):
        raise ValueError("Konfigurasi laporan ruang tidak valid.")
    url = f"http://{endpoint.netloc}/api/hermes/rooms/{room}/report"
    req = Request(url, headers={"Authorization": f"Bearer {token}"})
    with urlopen(req, timeout=75) as response:
        report = json.loads(response.read(64 * 1024))
    if report.get("room") != room:
        raise ValueError("Ruang pada respons Rust berbeda.")
    return report


def respond(message):
    method = message.get("method")
    params = message.get("params") or {}
    if method == "initialize":
        return {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}},
                "serverInfo": {"name": "grun-office-report", "version": "1.0.0"}}
    if method == "ping":
        return {}
    if method == "tools/list":
        return {"tools": [{"name": "read_room_report",
                           "description": "Read the verified report for the current room from Rust.",
                           "inputSchema": {"type": "object", "additionalProperties": False}}]}
    if method == "tools/call" and params.get("name") == "read_room_report":
        if params.get("arguments"):
            return {"isError": True, "content": [{"type": "text", "text": "Alat ini tidak menerima parameter."}]}
        try:
            return {"content": [{"type": "text", "text": json.dumps(read_report(), ensure_ascii=False)}]}
        except (HTTPError, URLError, OSError, ValueError):
            return {"isError": True, "content": [{"type": "text", "text": "Laporan ruang tidak tersedia dari Rust."}]}
    raise NotImplementedError


def main():
    for line in sys.stdin:
        try:
            message = json.loads(line)
            if not isinstance(message, dict) or "id" not in message:
                continue
            output = {"jsonrpc": "2.0", "id": message["id"]}
            try:
                output["result"] = respond(message)
            except NotImplementedError:
                output["error"] = {"code": -32601, "message": "Method not found"}
            print(json.dumps(output, ensure_ascii=False), flush=True)
        except (ValueError, TypeError):
            continue


if __name__ == "__main__":
    main()
