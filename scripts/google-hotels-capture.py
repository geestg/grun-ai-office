"""Capture the Rust planner's Google Hotels window on demand using SerpApi."""
import argparse
from datetime import date, datetime, timedelta, timezone
import fcntl
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import NamedTemporaryFile
from urllib.error import HTTPError, URLError
from urllib.parse import urlencode
from urllib.request import urlopen

WITA = timezone(timedelta(hours=8))
API = "https://serpapi.com"
PROPERTIES = ("Uluwatu", "Canggu", "Ubud")


def request(path, key, params):
    try:
        with urlopen(API + path + "?" + urlencode({**params, "api_key": key}), timeout=35) as response:
            data = json.load(response)
    except HTTPError as exc:
        raise RuntimeError(f"SerpApi HTTP {exc.code}") from None
    except (URLError, TimeoutError, ValueError):
        raise RuntimeError("Respons atau koneksi SerpApi gagal.") from None
    if data.get("error"):
        raise RuntimeError("SerpApi melaporkan pencarian gagal.")
    return data


def known_hotel(payload, property_name):
    name = str(payload.get("name", "")).casefold().replace("ü", "u")
    suffix = property_name.lower()
    return name in (f"grun {suffix}", f"grun resort {suffix}") or name == {
        "Canggu": "grun canggu garden - treehouse boutique",
        "Ubud": "grun ubud - treehouse studio",
    }.get(property_name)


def parameters(property_name, check_in):
    return {
        "engine": "google_hotels", "q": f"Grün {property_name}", "gl": "id", "hl": "id",
        "currency": "IDR", "adults": 2, "children": 0, "no_cache": "true",
        "check_in_date": str(check_in), "check_out_date": str(check_in + timedelta(days=1)),
    }


def save(path, payload, property_name, check_in):
    # The Rust reader needs provenance, the authorized parameters and the two price sections.
    details = payload.get("property_details") or payload
    data = {k: details[k] for k in ("name", "featured_prices", "prices") if k in details}
    data["search_parameters"] = {k: v for k, v in payload["search_parameters"].items() if k != "api_key"}
    data["search_metadata"] = {k: payload["search_metadata"].get(k) for k in ("id", "status", "processed_at", "created_at")}
    with NamedTemporaryFile(mode="w", encoding="utf-8", dir=path.parent, delete=False) as f:
        json.dump({
            "property": property_name, "check_in": str(check_in), "fetched_at": datetime.now(WITA).isoformat(),
            "response": data,
        }, f, ensure_ascii=False)
    os.replace(f.name, path)


def already_read(path, day):
    try:
        snapshot = json.loads(path.read_text(encoding="utf-8"))
        metadata = snapshot["response"]["search_metadata"]
        updated = metadata.get("processed_at") or metadata.get("created_at")
        return datetime.fromisoformat(updated.replace("Z", "+00:00")).astimezone(WITA).date() == day
    except (OSError, KeyError, ValueError, TypeError, AttributeError):
        return False


def capture(args):
    day = datetime.now(WITA).date()
    config = Path.home() / ".config/grun-ai-office/serpapi.env"
    key = os.environ.get("SERPAPI_API_KEY", "")
    if not key and config.is_file():
        key = next((line.split("=", 1)[1].strip().strip("\"'") for line in config.read_text().splitlines()
                    if line.startswith("SERPAPI_API_KEY=")), "")
    if not key:
        raise RuntimeError("Profil privat SerpApi belum terisi.")
    plan = json.loads(subprocess.check_output([args.backend, "--google-hotels-plan", str(day)], text=True))
    properties = (args.property,) if args.property else PROPERTIES
    dates = tuple(date.fromisoformat(d) for d in plan["check_in_dates_wita"])
    if args.check_in and (not args.property or args.check_in not in dates):
        raise RuntimeError("Tanggal tunggal memerlukan properti dan harus berada dalam cakupan hari WITA ini.")
    if args.check_in:
        dates = (args.check_in,)
    quota = request("/account.json", key, {}).get("total_searches_left")
    if not isinstance(quota, int) or quota < 1:
        raise RuntimeError("Kuota SerpApi tidak tersedia.")
    def search(params):
        nonlocal quota
        if quota <= 0:
            raise RuntimeError("Kuota SerpApi untuk pengambilan ini habis.")
        quota -= 1
        payload = request("/search.json", key, params)
        if payload.get("search_metadata", {}).get("status") != "Success":
            raise RuntimeError("Snapshot SerpApi tidak berstatus sukses.")
        return payload

    unsuccessful = False
    for property_name in properties:
        token = None
        for check_in in dates:
            path = args.directory / f"{property_name}-{check_in}.json"
            if already_read(path, day):
                continue
            params = parameters(property_name, check_in)
            try:
                if token is None:
                    payload = search(params)
                    details = payload.get("property_details") or payload
                    if not known_hotel(details, property_name):
                        matches = {p["property_token"] for p in payload.get("properties", [])
                                   if known_hotel(p, property_name) and p.get("type") == "hotel" and p.get("property_token")}
                        if len(matches) != 1:
                            raise RuntimeError("Identitas hotel belum tunggal.")
                        token = matches.pop()
                        payload = search({**params, "property_token": token})
                    else:
                        token = details.get("property_token")
                else:
                    payload = search({**params, "property_token": token})
                if not known_hotel(payload.get("property_details") or payload, property_name):
                    raise RuntimeError("Identitas hasil berbeda dari properti yang diminta.")
                save(path, payload, property_name, check_in)
                print(f"{property_name} {check_in}: snapshot disimpan.", flush=True)
            except RuntimeError as exc:
                print(f"{property_name} {check_in}: {exc}", file=sys.stderr, flush=True)
                unsuccessful = True
                if token is None or quota <= 0 or any(code in str(exc) for code in ("HTTP 401", "HTTP 403", "HTTP 429")):
                    break
    if unsuccessful:
        raise RuntimeError("Sebagian snapshot dalam cakupan ini belum tersedia.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--backend", required=True, type=Path)
    parser.add_argument("--directory", required=True, type=Path)
    parser.add_argument("--property", choices=PROPERTIES)
    parser.add_argument("--check-in", type=date.fromisoformat)
    args = parser.parse_args()
    args.directory = args.directory.resolve()
    repo = Path(__file__).resolve().parents[1]
    if repo == args.directory or repo in args.directory.parents or any((p / ".git").exists() for p in (args.directory, *args.directory.parents)):
        parser.error("Direktori snapshot harus di luar checkout Git.")
    args.directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    if args.directory.stat().st_mode & 0o077:
        parser.error("Gunakan direktori snapshot privat dengan mode 0700.")
    with (args.directory / ".capture.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        capture(args)


if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, OSError, ValueError, subprocess.CalledProcessError) as exc:
        sys.exit(str(exc) if isinstance(exc, RuntimeError) else "Pengambilan Google Hotels gagal sebelum menghasilkan snapshot.")
