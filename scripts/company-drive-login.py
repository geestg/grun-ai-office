#!/usr/bin/env python3
"""Authorize the company Drive connector from a local browser."""

import argparse
import base64
import hashlib
import hmac
import json
import os
from pathlib import Path
import secrets
import tempfile
import time
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.error import HTTPError, URLError
from urllib.parse import parse_qs, urlencode, urlsplit
from urllib.request import Request, urlopen

SCOPE = "https://www.googleapis.com/auth/drive"


def fetch_json(request, operation):
    try:
        with urlopen(request, timeout=20) as response:
            return json.load(response)
    except HTTPError as error:
        raise RuntimeError(f"{operation}: Google HTTP {error.code}") from None
    except (URLError, ValueError):
        raise RuntimeError(f"{operation}: respons Google tidak dapat dibaca") from None


def credentials(path):
    result = {}
    for line in path.read_text().splitlines():
        name, _, value = line.partition("=")
        if name in ("GRUN_GOOGLE_CLIENT_ID", "GRUN_GOOGLE_CLIENT_SECRET"):
            result[name] = value.strip().strip("\"'")
    return result["GRUN_GOOGLE_CLIENT_ID"], result["GRUN_GOOGLE_CLIENT_SECRET"]


def authorize(client_id, client_secret, destination, port, account):
    state = secrets.token_urlsafe(32)
    verifier = secrets.token_urlsafe(48)
    challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest())
    code = None
    denied = False

    class Callback(BaseHTTPRequestHandler):
        def log_message(self, *_):
            pass

        def do_GET(self):
            nonlocal code, denied
            url = urlsplit(self.path)
            values = parse_qs(url.query)
            supplied = values.get("state", [""])[0]
            if url.path != "/oauth/callback" or not hmac.compare_digest(supplied, state):
                self.send_error(404)
                return
            code = values.get("code", [None])[0]
            denied = code is None
            self.send_response(200)
            self.send_header("Content-Type", "text/plain; charset=utf-8")
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(b"Callback received. Check GRUN AI Office for the result.")

    with HTTPServer(("127.0.0.1", port), Callback) as server:
        server.timeout = 1
        redirect = f"http://127.0.0.1:{server.server_port}/oauth/callback"
        query = urlencode(dict(
            client_id=client_id, redirect_uri=redirect, response_type="code",
            scope=SCOPE, access_type="offline", prompt="consent select_account",
            login_hint=account, state=state, code_challenge_method="S256",
            code_challenge=challenge.rstrip(b"=").decode(),
        ))
        print("https://accounts.google.com/o/oauth2/v2/auth?" + query, flush=True)
        deadline = time.monotonic() + 900
        while code is None and not denied and time.monotonic() < deadline:
            server.handle_request()
    if code is None:
        raise RuntimeError("Otorisasi ditolak atau waktu callback habis.")
    form = urlencode(dict(
        code=code, client_id=client_id, client_secret=client_secret,
        redirect_uri=redirect, grant_type="authorization_code", code_verifier=verifier,
    ))
    token = fetch_json(Request("https://oauth2.googleapis.com/token", data=form.encode()), "OAuth")
    about = fetch_json(Request(
        "https://www.googleapis.com/drive/v3/about?fields=user(emailAddress)",
        headers={"Authorization": "Bearer " + token["access_token"]},
    ), "Drive about.get")
    if about.get("user", {}).get("emailAddress", "").lower() != account:
        raise RuntimeError("Drive about.get tidak mengonfirmasi akun perusahaan.")
    if SCOPE not in token.get("scope", "").split() or not token.get("refresh_token"):
        raise RuntimeError("Google belum memberi cakupan Drive penuh dan refresh token.")
    os.umask(0o077)
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(mode="w", dir=destination.parent, delete=False) as file:
        json.dump(dict(client_id=client_id, client_secret=client_secret,
                       refresh_token=token["refresh_token"], account=account), file)
    os.replace(file.name, destination)
    print("Drive about.get terverifikasi untuk " + account, flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--project-env", default=Path(".env"), type=Path)
    parser.add_argument("--output", default=Path.home() / ".config/grun-ai-office/company-drive.json",
                        type=Path)
    parser.add_argument("--client-config", type=Path, required=True,
                        help="Downloaded Google OAuth client JSON for the approved project")
    parser.add_argument("--port", type=int, default=42319)
    parser.add_argument("--account", required=True, help="Approved Google Workspace email")
    args = parser.parse_args()
    try:
        client_id, client_secret = credentials(args.project_env)
        profile = json.loads(args.client_config.read_text())
        redirect = f"http://127.0.0.1:{args.port}/oauth/callback"
        client = profile.get("web") or profile.get("installed") or {}
        if not hmac.compare_digest(client.get("client_id", ""), client_id):
            raise RuntimeError("ID klien pada konfigurasi Google berbeda dari .env proyek.")
        if "web" in profile and redirect not in client.get("redirect_uris", []):
            raise RuntimeError(f"Daftarkan {redirect} pada klien OAuth Web lalu unduh ulang konfigurasi.")
        if "web" not in profile and "installed" not in profile:
            raise RuntimeError("Jenis klien OAuth harus Web atau Desktop.")
        authorize(client_id, client_secret, args.output, args.port, args.account.strip().lower())
    except (RuntimeError, OSError, KeyError, ValueError) as error:
        parser.exit(1, f"{error}\n")
