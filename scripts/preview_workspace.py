#!/usr/bin/env python3
"""Jalankan preview Coordinator Workspace di 127.0.0.1:43112, terpisah dari preview :43102.

Port, nama proses, rilis, dan penyimpanan tugasnya sendiri. Sumber data dan PIN sama dengan :43102.
Briefing hari ini disalin dari :43102 setiap kali dijalankan, jadi preview ini tidak perlu menyusunnya
sendiri. Skrip ini tidak punya mode briefing atau timer.

    python3 scripts/preview_workspace.py            bangun HEAD lalu ganti preview workspace
    python3 scripts/preview_workspace.py --restart  jalankan ulang rilis terakhir dengan briefing terbaru
"""

import os
import shutil
import sys

import preview

BASELINE = preview.STATE / "tasks"
preview.PORT = 43112
preview.NAME = "grun-ui-workspace"
preview.STATE = preview.SERVICE / "preview-workspace"


def copy_briefings():
    for folder in ("briefings", "snapshots"):
        target = preview.STATE / "tasks" / folder
        target.mkdir(parents=True, exist_ok=True)
        for source in (BASELINE / folder).glob("*.json"):
            partial = target / f"{source.name}.salin"
            shutil.copy2(source, partial)
            partial.rename(target / source.name)


if __name__ == "__main__":
    if sys.argv[1:] not in ([], ["--restart"]):
        sys.exit(__doc__)
    os.umask(0o077)
    copy_briefings()
    preview.main()
