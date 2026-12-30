#!/usr/bin/env python3
"""Jalankan preview Coordinator Workspace di 127.0.0.1:43112, terpisah dari preview :43102.

Port, nama proses, rilis, dan penyimpanan tugasnya sendiri. Sumber data dan PIN sama dengan :43102.
Hasil terjadwal disalin dari :43102 setiap kali dijalankan. Selama preview ini hidup, satu proses kecil
memeriksa setiap menit apakah :43102 menyimpan hasil baru dan menyalinnya. Jadwalnya tetap satu dan
penyimpanan :43102 hanya dibaca. Skrip ini tidak punya mode briefing atau timer.

    python3 scripts/preview_workspace.py            bangun HEAD lalu ganti preview workspace
    python3 scripts/preview_workspace.py --restart  jalankan ulang rilis terakhir dengan briefing terbaru
"""

import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

sys.dont_write_bytecode = True
import preview  # noqa: E402

BASELINE = preview.STATE / "tasks"
preview.PORT = 43112
preview.NAME = "grun-ui-workspace"
preview.STATE = preview.SERVICE / "preview-workspace"


def copy_briefings():
    for folder in ("briefings", "snapshots"):
        for source in (BASELINE / folder).rglob("*.json"):
            target = preview.STATE / "tasks" / source.relative_to(BASELINE)
            if target.exists() and target.stat().st_mtime >= source.stat().st_mtime:
                continue
            target.parent.mkdir(parents=True, exist_ok=True)
            partial = target.with_name(f"{target.name}.salin")
            shutil.copy2(source, partial)
            partial.rename(target)


def follow(pid):
    """Salin hasil terjadwal yang baru sampai preview dengan pid ini berhenti atau diganti."""
    process = Path(f"/proc/{pid}/cmdline")
    while process.exists() and process.read_bytes().startswith(preview.NAME.encode()):
        try:
            copy_briefings()
        except OSError as error:  # berkas yang sedang diganti :43102 terbaca pada putaran berikutnya
            print("Salinan ditunda:", error, flush=True)
        time.sleep(60)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--ikuti"] and len(sys.argv) == 3 and sys.argv[2].isdigit():
        os.umask(0o077)
        follow(sys.argv[2])
        sys.exit()
    if sys.argv[1:] not in ([], ["--restart"]):
        sys.exit(__doc__)
    os.umask(0o077)
    copy_briefings()
    preview.main()
    pid = json.loads((preview.STATE / "running.json").read_text())["pid"]
    with open(preview.STATE / "ikuti.log", "ab") as log:
        subprocess.Popen([sys.executable, __file__, "--ikuti", str(pid)], stdin=subprocess.DEVNULL,
                         stdout=log, stderr=log, start_new_session=True)
    print("Hasil terjadwal :43102 diikuti setiap menit.")
