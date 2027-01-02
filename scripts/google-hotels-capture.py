#!/usr/bin/env python3
"""Ambil harga Google Hotels lewat SerpApi untuk cakupan yang direncanakan backend Rust.

    python3 scripts/google-hotels-capture.py --rencana     cakupan dan jumlah pencariannya, tanpa jaringan
    python3 scripts/google-hotels-capture.py --jadwal      putaran terjadwal: rencana saja sampai P3 tercatat
    python3 scripts/google-hotels-capture.py --izinkan TANGGAL RUJUKAN PENCARIAN_PER_BULAN
    python3 scripts/google-hotels-capture.py --cabut       kembali ke rencana saja
    python3 scripts/google-hotels-capture.py --pasang      pasang jadwal dari HEAD, hanya setelah P3 tercatat
    python3 scripts/google-hotels-capture.py --backend BINER --directory FOLDER [--property NAMA [--check-in TANGGAL]]

Satu pencarian memuat semua penjual untuk satu properti dan satu malam. Cakupannya 30 malam setiap hari dan 90 malam
setiap Senin. Malam terdekat selalu didahulukan. Izin yang lebih kecil dari kebutuhan sebulan dibagi rata per hari, jadi
yang terpotong hanya malam yang paling jauh.
"""
import argparse
from datetime import date, datetime, timedelta, timezone
import fcntl
from itertools import product
import json
import math
import os
from pathlib import Path
import subprocess
import sys
from tempfile import NamedTemporaryFile
from urllib.error import HTTPError, URLError
from urllib.parse import urlencode
from urllib.request import urlopen

import vhp

WITA = timezone(timedelta(hours=8))
# Alamat lain hanya diterima untuk server tiruan di laptop ini.
MOCK = os.environ.get("GRUN_SERPAPI_MOCK_URL", "")
API = MOCK if MOCK.startswith("http://127.0.0.1:") else "https://serpapi.com"
PROPERTIES = ("Uluwatu", "Canggu", "Ubud")
SERVICE = Path.home() / ".local/state/grun-ai-office"
# Folder yang dibaca aplikasi, sama dengan HOTELS di preview.py. Tanggal di namanya hanya tanggal pengambilan pertama.
SNAPSHOTS = SERVICE / "google-hotels-2026-12-22"
STATE = SERVICE / "google-hotels"
TOKENS = STATE / "property-token.json"
LEDGER = STATE / "pencarian.json"
PLAN = STATE / "rencana.json"
PERMIT = Path.home() / ".config/grun-ai-office/google-hotels-izin.json"
JOB = "grun-google-hotels"
WAITING = "P3: kuota dan jadwal pengambilan harga belum disetujui"


def stored(path):
    return json.loads(path.read_text(encoding="utf-8")) if path.exists() else {}


def keep(path, value):
    vhp.write(path, json.dumps(value, ensure_ascii=False, indent=2).encode())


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


def remembered(directory):
    """ID properti dicari sekali, lalu disimpan. Pengambilan lama yang sudah memuatnya ikut dipakai."""
    tokens = stored(TOKENS)
    for path in sorted(directory.glob("*.json")):
        try:
            snapshot = json.loads(path.read_text(encoding="utf-8"))
            name, token = snapshot["property"], snapshot["response"]["search_parameters"].get("property_token")
        except (OSError, ValueError, KeyError, TypeError, AttributeError):
            continue
        if token and name in PROPERTIES and known_hotel(snapshot["response"], name):
            tokens.setdefault(name, token)
    return tokens


def spent(period):
    """Pencarian yang tercatat untuk satu bulan (YYYY-MM) atau satu hari (YYYY-MM-DD)."""
    return stored(LEDGER).get(period, 0)


def share(limit, day, need):
    """Sisa pencarian hari ini. Izin yang lebih kecil dari kebutuhan sebulan dibagi rata ke hari yang tersisa."""
    month, today = spent(f"{day:%Y-%m}"), spent(f"{day}")
    if limit >= need:
        return limit - month
    left = ((day.replace(day=28) + timedelta(4)).replace(day=1) - day).days
    return min(limit - month, math.ceil((limit - month + today) / left) - today)


def window(backend, day):
    return tuple(date.fromisoformat(d) for d in json.loads(subprocess.check_output([backend, "--google-hotels-plan", str(day)], text=True))["check_in_dates_wita"])


def monthly(backend, day):
    """Pencarian untuk satu bulan kalender penuh menurut rencana yang sama."""
    first = day.replace(day=1)
    days = [first + timedelta(n) for n in range(31) if (first + timedelta(n)).month == day.month]
    monday = next(d for d in days if d.weekday() == 0)
    usual, full = len(window(backend, monday + timedelta(1))), len(window(backend, monday))
    return len(PROPERTIES) * sum(full if d.weekday() == 0 else usual for d in days)


def plan(backend, directory):
    """Rencana hari ini, tanpa jaringan. Mengembalikan izin yang berlaku, atau kosong."""
    day = datetime.now(WITA).date()
    dates = window(backend, day)
    todo = sum(not already_read(directory / f"{name}-{night}.json", day) for night, name in product(dates, PROPERTIES))
    permit, used = stored(PERMIT), spent(f"{day:%Y-%m}")
    limit = permit.get("pencarian_per_bulan", 0)
    need = monthly(backend, day)
    print(f"Google Hotels lewat SerpApi, {day:%d-%m-%Y} WITA: {'aktif' if permit else 'rencana saja, menunggu ' + WAITING}.")
    print(f"  Hari ini {len(dates)} malam x {len(PROPERTIES)} properti = {len(dates) * len(PROPERTIES)} pencarian, {todo} belum diambil.")
    print(f"  Sebulan penuh {need} pencarian. Tercatat bulan ini {used}" + (f" dari izin {limit}." if permit else "."))
    print(f"  ID properti tersimpan: {len(remembered(directory))} dari {len(PROPERTIES)}.")
    if permit and limit < need:
        print("  Izinnya lebih kecil dari kebutuhan sebulan penuh. Pencariannya dibagi rata per hari, mulai dari malam terdekat.")
    keep(PLAN, {"mode": "aktif" if permit else "rencana", "menunggu": [] if permit else [WAITING], "terpakai_bulan_ini": used, "batas_bulanan": limit, "kebutuhan_bulanan": need})
    return permit


def allow(day, reference, limit):
    """Mencatat keputusan P3, bukan memberikannya."""
    try:
        date.fromisoformat(day)
        limit = int(limit)
    except ValueError:
        sys.exit("P3 membutuhkan tanggal YYYY-MM-DD, rujukan, dan batas pencarian per bulan. Tidak ada yang diubah.")
    if not reference.strip() or limit < 1:
        sys.exit("Rujukan tidak boleh kosong dan batas pencarian sedikitnya 1. Tidak ada yang diubah.")
    keep(PERMIT, {"tanggal": day, "rujukan": reference.strip(), "pencarian_per_bulan": limit})


def units(script):
    # Sesudah penarikan VHP pukul 06:20 dan sebelum briefing pukul 08:05.
    return {f"{JOB}.service": f"""[Unit]
Description=GRÜN AI Office: ambil harga Google Hotels

[Service]
Type=oneshot
ExecStart=/usr/bin/python3 {script} --jadwal
UMask=0077
Nice=10
TimeoutStartSec=60min
""", f"{JOB}.timer": """[Unit]
Description=Jadwal harga Google Hotels (WITA)

[Timer]
OnCalendar=*-*-* 06:40:00 Asia/Makassar
Persistent=true

[Install]
WantedBy=timers.target
"""}


def capture(args, limit=None):
    day = datetime.now(WITA).date()
    config = Path.home() / ".config/grun-ai-office/serpapi.env"
    key = os.environ.get("SERPAPI_API_KEY", "")
    if not key and config.is_file():
        key = next((line.split("=", 1)[1].strip().strip("\"'") for line in config.read_text().splitlines()
                    if line.startswith("SERPAPI_API_KEY=")), "")
    if not key:
        raise RuntimeError("Profil privat SerpApi belum terisi.")
    properties = (args.property,) if args.property else PROPERTIES
    dates = window(args.backend, day)
    if args.check_in and (not args.property or args.check_in not in dates):
        raise RuntimeError("Tanggal tunggal memerlukan properti dan harus berada dalam cakupan hari WITA ini.")
    if args.check_in:
        dates = (args.check_in,)
    quota = request("/account.json", key, {}).get("total_searches_left")
    month = f"{day:%Y-%m}"
    if not isinstance(quota, int) or quota < 1:
        raise RuntimeError("Kuota SerpApi tidak tersedia.")
    if limit is not None:
        quota = min(quota, share(limit, day, monthly(args.backend, day)))
    def search(params):
        nonlocal quota
        if quota <= 0:
            raise RuntimeError("Kuota SerpApi untuk pengambilan ini habis.")
        quota -= 1
        # Dicatat sebelum dikirim, supaya pencarian yang putus di tengah tetap terhitung.
        keep(LEDGER, {**stored(LEDGER), month: spent(month) + 1, f"{day}": spent(f"{day}") + 1})
        payload = request("/search.json", key, params)
        if payload.get("search_metadata", {}).get("status") != "Success":
            raise RuntimeError("Snapshot SerpApi tidak berstatus sukses.")
        return payload

    tokens = remembered(args.directory)
    unsuccessful, refused = False, set()
    for check_in, property_name in product(dates, properties):
        path = args.directory / f"{property_name}-{check_in}.json"
        if property_name in refused or already_read(path, day):
            continue
        if limit is not None and quota <= 0:
            print("Jatah pencarian hari ini habis. Malam yang lebih jauh belum diambil.", flush=True)
            break
        params = parameters(property_name, check_in)
        try:
            if property_name in tokens:
                payload = search({**params, "property_token": tokens[property_name]})
            else:
                payload = search(params)
                details = payload.get("property_details") or payload
                token = details.get("property_token")
                if not known_hotel(details, property_name):
                    matches = {p["property_token"] for p in payload.get("properties", [])
                               if known_hotel(p, property_name) and p.get("type") == "hotel" and p.get("property_token")}
                    if len(matches) != 1:
                        refused.add(property_name)
                        raise RuntimeError("Identitas hotel belum tunggal.")
                    token = matches.pop()
                    payload = search({**params, "property_token": token})
                if token:
                    tokens[property_name] = token
            if not known_hotel(payload.get("property_details") or payload, property_name):
                refused.add(property_name)
                raise RuntimeError("Identitas hasil berbeda dari properti yang diminta.")
            keep(TOKENS, tokens)
            save(path, payload, property_name, check_in)
            print(f"{property_name} {check_in}: snapshot disimpan.", flush=True)
        except RuntimeError as exc:
            print(f"{property_name} {check_in}: {exc}", file=sys.stderr, flush=True)
            unsuccessful = True
            if quota <= 0 or any(code in str(exc) for code in ("HTTP 401", "HTTP 403", "HTTP 429")):
                break
    if unsuccessful:
        raise RuntimeError("Sebagian snapshot dalam cakupan ini belum tersedia.")


def locked(args, limit=None):
    args.directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    if args.directory.stat().st_mode & 0o077:
        sys.exit("Gunakan direktori snapshot privat dengan mode 0700.")
    with (args.directory / ".capture.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        capture(args, limit)


def main():
    os.umask(0o077)
    match sys.argv[1:]:
        case ["--rencana"]:
            plan(vhp.binary(), SNAPSHOTS)
            return
        case ["--jadwal"]:
            permit = plan(vhp.binary(), SNAPSHOTS)
            if permit:
                locked(argparse.Namespace(backend=vhp.binary(), directory=SNAPSHOTS, property=None, check_in=None), permit["pencarian_per_bulan"])
            return
        case ["--izinkan", day, reference, limit]:
            allow(day, reference, limit)
            plan(vhp.binary(), SNAPSHOTS)
            return
        case ["--cabut"]:
            PERMIT.unlink(missing_ok=True)
            plan(vhp.binary(), SNAPSHOTS)
            return
        case ["--pasang"]:
            if not stored(PERMIT):
                sys.exit(f"Menunggu {WAITING}. Tidak ada yang dipasang.")
            vhp.install(JOB, SERVICE / "google-hotels-job", Path(__file__).name, units, ("vhp.py",))
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--backend", required=True, type=Path)
    parser.add_argument("--directory", required=True, type=Path)
    parser.add_argument("--property", choices=PROPERTIES)
    parser.add_argument("--check-in", type=date.fromisoformat)
    args = parser.parse_args()
    args.directory = args.directory.resolve()
    repo = Path(__file__).resolve().parents[1]
    if repo == args.directory or repo in args.directory.parents or any((p / ".git").exists() for p in (args.directory, *args.directory.parents)):
        parser.error("Direktori snapshot harus di luar checkout Git.")
    locked(args)


if __name__ == "__main__":
    try:
        main()
    except (RuntimeError, OSError, ValueError, subprocess.CalledProcessError) as exc:
        sys.exit(str(exc) if isinstance(exc, RuntimeError) else "Pengambilan Google Hotels gagal sebelum menghasilkan snapshot.")
