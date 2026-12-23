#!/usr/bin/env python3
"""Sign in to the pilot Supabase account from a private local terminal."""

import base64
import fcntl
import getpass
import json
import os
from pathlib import Path
import re
import tempfile
from urllib.error import HTTPError, URLError
from urllib.parse import urlsplit
from urllib.request import build_opener, HTTPRedirectHandler, Request
import warnings


PREFIX = "GRUN_SUPABASE_RO_"
PROFILE = Path.home() / ".config/grun-ai-office/supabase-ro.env"
ROLE = "ai_office_uluwatu_reader"
VIEW = "ai_office_sales_uluwatu_pilot"


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, *args, **kwargs):
        return None


def read_profile():
    if PROFILE.is_symlink() or PROFILE.stat().st_mode & 0o777 != 0o600:
        raise ValueError("Gunakan profil Supabase privat dengan mode 0600.")
    settings = {}
    for line in PROFILE.read_text().splitlines():
        match = re.fullmatch(r"\s*(?:export\s+)?(GRUN_SUPABASE_RO_\w+)\s*=\s*(.*?)\s*", line)
        if match:
            settings[match[1].removeprefix(PREFIX)] = match[2].strip("'\"")
    return settings


def claims(token):
    payload = token.split(".")[1]
    return json.loads(base64.urlsafe_b64decode(payload + "=" * (-len(payload) % 4)))


def login(email, password):
    lock_path = PROFILE.with_suffix(".env.lock")
    flags = os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW
    with os.fdopen(os.open(lock_path, flags, 0o600), "r+") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        profile = read_profile()
        url = urlsplit(profile["URL"])
        key = profile["PUBLISHABLE_KEY"]
        if (url.scheme != "https" or not re.fullmatch(r"[a-z0-9-]+\.supabase\.co", url.netloc)
                or url.path not in ("", "/") or url.query or url.fragment
                or not re.fullmatch(r"sb_publishable_[A-Za-z0-9_.-]+", key)
                or profile["VIEW"] != VIEW):
            raise ValueError("URL, publishable key, atau view pilot tidak sesuai.")
        issuer = profile["URL"].rstrip("/") + "/auth/v1"
        previous = claims(profile["ACCESS_TOKEN"])
        request = Request(
            issuer + "/token?grant_type=password",
            data=json.dumps({"email": email, "password": password}).encode(),
            headers={"apikey": key, "Content-Type": "application/json"},
        )
        try:
            with build_opener(NoRedirect()).open(request, timeout=10) as response:
                session = json.loads(response.read(16384))
        except HTTPError as error:
            raise ValueError(f"Login Supabase ditolak (HTTP {error.code}).") from None
        except (URLError, TimeoutError):
            raise ValueError("Koneksi login Supabase gagal.") from None
        access = session["access_token"]
        refresh = session["refresh_token"]
        current = claims(access)
        if (current.get("role") != ROLE or not current.get("sub")
                or current["sub"] != previous.get("sub") or current.get("iss") != issuer
                or not current.get("session_id")
                or not all(re.fullmatch(r"[A-Za-z0-9_.-]+", token) for token in (access, refresh))):
            raise ValueError("Supabase tidak mengembalikan sesi akun pembaca pilot yang sama.")
        updated = dict(URL=profile["URL"], VIEW=VIEW, PUBLISHABLE_KEY=key,
                       ACCESS_TOKEN=access, REFRESH_TOKEN=refresh)
        fd, temp_path = tempfile.mkstemp(prefix=".supabase-ro-", dir=PROFILE.parent)
        try:
            with os.fdopen(fd, "w") as output:
                output.writelines(f"{PREFIX}{name}={value}\n" for name, value in updated.items())
                output.flush()
                os.fsync(output.fileno())
            os.replace(temp_path, PROFILE)
            directory = os.open(PROFILE.parent, os.O_RDONLY | os.O_DIRECTORY)
            try:
                os.fsync(directory)
            finally:
                os.close(directory)
        finally:
            Path(temp_path).unlink(missing_ok=True)


if __name__ == "__main__":
    try:
        with warnings.catch_warnings():
            warnings.simplefilter("error", getpass.GetPassWarning)
            email = getpass.getpass("Email Supabase akun pembaca pilot (tersembunyi): ")
            password = getpass.getpass("Kata sandi Supabase (tersembunyi): ")
        login(email, password)
    except (getpass.GetPassWarning, EOFError, KeyboardInterrupt):
        raise SystemExit("Login dibatalkan. Jalankan dari terminal interaktif di Asus.") from None
    except Exception as error:
        if type(error) is ValueError:
            raise SystemExit(str(error)) from None
        raise SystemExit("Login gagal atau format profil tidak valid.") from None
    print("Sesi Supabase akun pembaca pilot tersimpan.")
