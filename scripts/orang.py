#!/usr/bin/env python3
"""Kelola kode masuk per orang untuk GRÜN AI Office. Dijalankan pemilik sistem di mesin yang menjalankan server.

Tanpa daftar ini kantor memakai satu PIN bersama. Setelah ada, PIN bersama hanya dapat membaca, keputusan
rekomendasi memerlukan kode manager atau administrator, dan setiap pembukaan laporan dicatat beserta nama pembukanya.

    python3 scripts/orang.py                            daftar nama dan perannya, tanpa kode
    python3 scripts/orang.py --tambah "Nama" manager    buat kode baru dan tampilkan satu kali
    python3 scripts/orang.py --tambah "Nama" pembaca
    python3 scripts/orang.py --tambah "Nama" administrator    hak manager, ditambah membaca jejak akses
    python3 scripts/orang.py --hapus "Nama"

Perubahan berlaku setelah server dijalankan ulang: python3 scripts/preview_workspace.py --restart
"""

import json
import os
import re
import secrets
import stat
import sys
from pathlib import Path

ROLES = ("administrator", "manager", "pembaca")
PEOPLE = Path(os.environ.get("GRUN_PEOPLE") or Path.home() / ".config/grun-ai-office/orang.json")


def read():
    if not PEOPLE.exists():
        return []
    if PEOPLE.stat().st_mode & (stat.S_IRWXG | stat.S_IRWXO):
        sys.exit(f"{PEOPLE} harus bermode 0600.")
    return json.loads(PEOPLE.read_text())["orang"]


def write(people):
    if not people:
        PEOPLE.unlink(missing_ok=True)
        return
    PEOPLE.parent.mkdir(parents=True, exist_ok=True)
    fresh = PEOPLE.with_suffix(".baru")
    fresh.unlink(missing_ok=True)
    with os.fdopen(os.open(fresh, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as file:
        json.dump({"orang": people}, file, ensure_ascii=False, indent=1)
    fresh.replace(PEOPLE)


def add(name, role):
    people = read()
    if role not in ROLES:
        sys.exit(f"Peran harus salah satu dari: {', '.join(ROLES)}.")
    if not 1 <= len(name) <= 40 or name != name.strip() or not re.fullmatch(r"[\w .'-]+", name) or "_" in name:
        sys.exit("Nama berisi 1 sampai 40 huruf, angka, spasi, titik, atau tanda hubung.")
    if any(person["nama"].lower() == name.lower() for person in people):
        sys.exit(f"{name} sudah terdaftar. Hapus dulu untuk membuat kode baru.")
    used = {person["kode"] for person in people}
    code = next(code for code in iter(lambda: f"{secrets.randbelow(10**8):08d}", None) if code not in used)
    write([*people, {"nama": name, "peran": role, "kode": code}])
    print(f"Kode {name} ({role}): {code}")
    print("Kode ini hanya ditampilkan sekali. Sampaikan langsung kepada orangnya, jangan lewat chat atau email.")


def remove(name):
    people = read()
    left = [person for person in people if person["nama"].lower() != name.lower()]
    if len(left) == len(people):
        sys.exit(f"{name} tidak terdaftar.")
    write(left)
    print(f"{name} dihapus." + ("" if left else " Daftarnya kosong, jadi kantor kembali memakai PIN bersama."))


if __name__ == "__main__":
    os.umask(0o077)
    match sys.argv[1:]:
        case []:
            people = read()
            print("\n".join(f"{person['nama']} · {person['peran']}" for person in people) or "Belum ada kode per orang. Kantor memakai PIN bersama.")
        case ["--tambah", name, role]:
            add(name, role)
        case ["--hapus", name]:
            remove(name)
        case _:
            sys.exit(__doc__)
