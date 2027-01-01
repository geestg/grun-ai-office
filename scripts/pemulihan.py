#!/usr/bin/env python3
"""Rancangan pemulihan preview :43102 dan :43112 setelah WSL dimulai ulang.

Setiap preview mendapat satu unit systemd pengguna yang menyalakan rilis tercatat. Unit itu tidak membangun,
tidak mengganti rilis, dan tidak berbuat apa-apa bila port-nya sudah terpakai. Penyimpanannya tetap yang lama.

    python3 scripts/pemulihan.py           keadaan sekarang dan isi unitnya; tidak mengubah apa pun
    python3 scripts/pemulihan.py --pasang  pasang dan aktifkan untuk awal WSL berikutnya; perlu persetujuan

`--pasang` tidak menyentuh preview yang sedang berjalan, :3101, atau timer briefing.
"""

import json
import subprocess
import sys
import tempfile
from pathlib import Path

sys.dont_write_bytecode = True
import briefing_job as job  # noqa: E402
import preview  # noqa: E402

INSTALLED = preview.SERVICE / "pemulihan"
SCRIPTS = ("preview.py", "preview_workspace.py")
# Nama unit, skrip, port, dan folder rilisnya.
PREVIEWS = (("grun-preview-43102", "preview.py", 43102, preview.SERVICE / "preview"),
            ("grun-preview-43112", "preview_workspace.py", 43112, preview.SERVICE / "preview-workspace"))


def unit(script, port):
    return f"""[Unit]
Description=GRÜN AI Office preview :{port} dari rilis tercatat
StartLimitIntervalSec=10min
StartLimitBurst=3

[Service]
Type=exec
ExecStart=/usr/bin/python3 {script} --layani
UMask=0077
# Berhenti karena SIGTERM berarti diganti scripts/preview.py, jadi tidak dinyalakan lagi.
Restart=on-failure
RestartSec=30s

[Install]
WantedBy=default.target
"""


def show():
    for name, _, port, state in PREVIEWS:
        record = state / "running.json"
        sha = json.loads(record.read_text())["sha"][:7] if record.exists() else "belum ada rilis"
        pid = preview.listener(port)
        installed = "terpasang" if (job.UNITS / f"{name}.service").exists() else "belum terpasang"
        print(f":{port}  rilis {sha}  {'hidup, pid ' + str(pid) if pid else 'mati'}  unit {name} {installed}")
    for name, script, port, _ in PREVIEWS:
        print(f"\n# {name}.service\n{unit(INSTALLED / '<commit>' / script, port)}", end="")


def install():
    git = lambda *args: subprocess.check_output(["git", "-C", str(preview.ROOT), *args])
    if git("status", "--porcelain", "--untracked-files=no").strip():
        sys.exit("Ada perubahan yang belum di-commit. Unit hanya dipasang dari commit.")
    folder = INSTALLED / git("rev-parse", "--short=7", "HEAD").decode().strip()
    wanted = {f"{name}.service": unit(folder / script, port) for name, script, port, _ in PREVIEWS}
    for name in SCRIPTS:
        job.write(folder / name, git("show", f"HEAD:scripts/{name}"))
    # `verify` mengganti soket kontrol systemd di runtime dir-nya, jadi selalu memakai direktori sementara.
    with tempfile.TemporaryDirectory() as away:
        for name, text in wanted.items():
            Path(away, name).write_text(text)
        check = subprocess.run(["systemd-analyze", "--user", "verify", *(f"{away}/{name}" for name in wanted)],
                               env={"PATH": "/usr/bin:/bin", "HOME": away, "XDG_RUNTIME_DIR": away}, text=True, capture_output=True)
        problems = [line for line in check.stderr.splitlines() if "grun-preview" in line]
        if check.returncode or problems:
            sys.exit("Unit tidak lolos pemeriksaan. Tidak ada yang dipasang.\n" + check.stderr)
    for name, text in wanted.items():
        job.write(job.UNITS / name, text.encode())
    job.control("daemon-reload")
    job.control("enable", *wanted)  # tanpa --now: preview yang berjalan dibiarkan
    print(f"Unit terpasang dari {folder.name}: {', '.join(wanted)}. Berlaku pada awal WSL berikutnya.")
    print("Membatalkan: systemctl --user disable " + " ".join(wanted))


if __name__ == "__main__":
    if sys.argv[1:] not in ([], ["--pasang"]):
        sys.exit(__doc__)
    install() if sys.argv[1:] else show()
