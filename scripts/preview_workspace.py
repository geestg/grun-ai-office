#!/usr/bin/env python3
"""Jalankan preview Coordinator Workspace di 127.0.0.1:43112, terpisah dari preview :43102.

Port, nama proses, rilis, dan penyimpanan tugasnya sendiri. Sumber data dan PIN sama dengan :43102.
Briefing terjadwal hanya terbit di :43102. Preview ini membaca penyimpanan briefing itu dan menyamakan
salinannya setiap kali halaman meminta data, jadi tidak pernah menerbitkan nomor versi sendiri.
Laporan yang diminta dan revisinya tetap disimpan di sini. Skrip ini tidak punya mode briefing atau timer.

    python3 scripts/preview_workspace.py            bangun HEAD lalu ganti preview workspace
    python3 scripts/preview_workspace.py --restart  jalankan ulang rilis terakhir
    python3 scripts/preview_workspace.py --layani   nyalakan rilis terakhir hanya bila port-nya kosong
"""

import os
import sys

sys.dont_write_bytecode = True
import preview  # noqa: E402

OFFICIAL = preview.STATE / "tasks"
PEOPLE = preview.CONFIG / "orang.json"
preview.PORT = 43112
preview.NAME = "grun-ui-workspace"
preview.STATE = preview.SERVICE / "preview-workspace"
shared = preview.environment


def environment():
    # Agregat VHP yang sudah ditarik scripts/vhp.py. Server hanya membacanya; kredensial VHP tidak diberikan.
    env = {**shared(), "GRUN_BRIEFING_OFFICIAL_DIR": str(OFFICIAL), "GRUN_VHP_DATA_DIR": str(preview.SERVICE / "vhp")}
    # Kode per orang dibuat scripts/orang.py. Tanpa berkas itu kantor tetap memakai PIN bersama.
    if PEOPLE.exists():
        env["GRUN_PEOPLE"] = str(PEOPLE)
    return env


if __name__ == "__main__":
    if sys.argv[1:] not in ([], ["--restart"], ["--layani"]):
        sys.exit(__doc__)
    os.umask(0o077)
    preview.environment = environment
    preview.main()
    if sys.argv[1:] != ["--layani"]:
        print("Briefing resmi dibaca dari :43102.")
