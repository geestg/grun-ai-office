#!/usr/bin/env python3
"""Bangun HEAD dan jalankan preview kantor di Asus pada 127.0.0.1:43102.

Frontend dan backend berasal dari satu SHA di folder rilis terpisah. Skrip ini hanya mengganti
proses preview miliknya sendiri; layanan aktif di :3101 diperiksa tetapi tidak disentuh.
Modelnya selalu GPT-6 Luna. Rahasia dibaca dari berkas privat dan tidak pernah dicetak.

    python3 scripts/preview.py            bangun HEAD lalu ganti preview
    python3 scripts/preview.py --restart  jalankan ulang rilis terakhir, misalnya setelah key diisi
    python3 scripts/preview.py --briefing perbarui snapshot dan briefing preview satu kali
    python3 scripts/preview.py --timer    pasang unit timer briefing preview tanpa mengaktifkannya
"""

import json
import os
import re
import shutil
import signal
import stat
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

PORT = 43102
NAME = "grun-ui-preview"
ROOT = Path(__file__).resolve().parent.parent
HOME = Path.home()
CONFIG = HOME / ".config/grun-ai-office"
SERVICE = HOME / ".local/state/grun-ai-office"
STATE = SERVICE / "preview"
LUNA_ENV = CONFIG / "luna.env"
OFFICE_CODES = SERVICE / "fixture-runtime-4eb331b/office-codes.json"
HOTELS = SERVICE / "google-hotels-2026-12-22"
FORECAST = SERVICE / "vhp-forecast.json"
# Berisi GRUN_SALES_CRM_SHEET=<id> setelah pemilik CRM menyetujui pembacaannya.
CRM_ENV = CONFIG / "sales-crm.env"
WINDSOR_ENV = HOME / "src/grun-ai-office/.env"


UNITS = HOME / ".config/systemd/user"
JOB = "grun-briefing-preview"
# Pemuatan VHP teramati pukul 07:57, 12:57, dan 18:57 WITA. Jeda delapan menit memberi waktu selesai.
SCHEDULE = ("08:05", "13:05", "19:05")


def private_env(path, names):
    if not path.exists():
        return {}
    if path.stat().st_mode & (stat.S_IRWXG | stat.S_IRWXO):
        sys.exit(f"{path} harus bermode 0600.")
    found = re.findall(r"^\s*(?:export\s+)?([A-Z_0-9]+)=(.*)$", path.read_text(), re.M)
    values = {name: value.strip().strip("\"'") for name, value in found if name in names}
    return {name: value for name, value in values.items() if value}


def environment():
    env = {
        "PATH": "/usr/bin:/bin",
        "HOME": str(HOME),
        "PORT": str(PORT),
        "A2A_PUBLIC_URL": f"http://127.0.0.1:{PORT}",
        "TASK_DATA_DIR": str(STATE / "tasks"),
        "RATE_PER_MINUTE": "120",
        # PIN kantor dan sesi Supabase sama dengan layanan aktif.
        "ACCESS_CODE": json.loads(OFFICE_CODES.read_text())["office"],
        "GRUN_SUPABASE_RO_PROFILE": str(CONFIG / "supabase-ro.env"),
        "GRUN_SUPABASE_RO_V3_VIEW": "ai_office_sales_uluwatu_pickup_pilot",
        "GRUN_GOOGLE_HOTELS_SNAPSHOTS": str(HOTELS),
    }
    if FORECAST.exists():
        env["GRUN_VHP_FORECAST"] = str(FORECAST)
    env.update(private_env(WINDSOR_ENV, {"WINDSOR_API_KEY"}))
    env.update(private_env(CRM_ENV, {"GRUN_SALES_CRM_SHEET"}))
    env.update(private_env(LUNA_ENV, {"GRUN_RUST_OPENAI_API_KEY", "GRUN_LUNA_APPROVED_SOURCES"}))
    return env


def listener(port):
    out = subprocess.check_output(["ss", "-ltnpH", f"sport = :{port}"], text=True)
    found = re.search(r"pid=(\d+)", out)
    return int(found.group(1)) if found else None


def build():
    git = lambda *args: subprocess.check_output(["git", "-C", str(ROOT), *args], text=True).strip()
    if git("status", "--porcelain", "--untracked-files=no"):
        sys.exit("Ada perubahan yang belum di-commit. Preview hanya dibangun dari commit.")
    sha = git("rev-parse", "HEAD")
    release = STATE / f"release-{sha[:7]}"
    binary = release / "grun-ai-office"
    if not binary.exists():
        release.mkdir(parents=True, exist_ok=True)
        archive = subprocess.Popen(["git", "-C", str(ROOT), "archive", sha], stdout=subprocess.PIPE)
        subprocess.run(["tar", "-x", "-C", str(release)], stdin=archive.stdout, check=True)
        if archive.wait():
            sys.exit("Isi commit tidak dapat disalin.")
        modules = release / "node_modules"
        # Tautan per paket, supaya cache Vite tidak ditulis ke node_modules repo.
        modules.mkdir(exist_ok=True)
        for package in (ROOT / "node_modules").resolve().iterdir():
            if not package.name.startswith(".vite") and not (modules / package.name).is_symlink():
                (modules / package.name).symlink_to(package)
        target = HOME / ".cache/grun-ui-preview-target"
        env = {**os.environ, "CARGO_TARGET_DIR": str(target),
               "PATH": f"{HOME}/.cargo/bin:{os.environ['PATH']}"}
        web = subprocess.Popen(["npm", "run", "build", "--silent"], cwd=release, env=env)
        rust = subprocess.run(["cargo", "build", "--locked", "--manifest-path", "backend/Cargo.toml",
                               "--bin", "grun-ai-office"], cwd=release, env=env)
        if web.wait() or rust.returncode:
            sys.exit("Build gagal. Preview yang berjalan tidak diganti.")
        partial = release / "grun-ai-office.baru"
        partial.write_bytes((target / "debug/grun-ai-office").read_bytes())
        partial.chmod(0o700)
        partial.rename(binary)
    return sha, release


def stop(pid):
    process = Path(f"/proc/{pid}")
    if not (process / "cmdline").read_bytes().startswith(NAME.encode()) or \
            "grun-ai-office.service" in (process / "cgroup").read_text():
        sys.exit(f"Port {PORT} dipakai proses lain (pid {pid}). Tidak ada yang dihentikan.")
    os.kill(pid, signal.SIGTERM)
    for _ in range(100):
        if listener(PORT) is None:
            return
        time.sleep(0.1)
    sys.exit("Preview lama tidak berhenti.")


def briefing(release):
    """Satu kali jalan memakai rilis dan penyimpanan preview yang sedang dipakai."""
    env = environment()
    os.chdir(release)
    os.execve(release / "grun-ai-office", [JOB, "--briefing-daily"], env)


def timer():
    times = "\n".join(f"OnCalendar=*-*-* {at}:00 Asia/Makassar" for at in SCHEDULE)
    service = f"""[Unit]
Description=GRÜN AI Office preview: briefing setelah pemuatan VHP
StartLimitIntervalSec=1h
StartLimitBurst=4

[Service]
Type=oneshot
ExecStart=/usr/bin/python3 {ROOT}/scripts/preview.py --briefing
UMask=0077
TimeoutStartSec=5min
Restart=on-failure
RestartSec=10min
"""
    schedule = f"""[Unit]
Description=Jadwal briefing preview GRÜN AI Office (WITA)

[Timer]
{times}
Persistent=true

[Install]
WantedBy=timers.target
"""
    UNITS.mkdir(parents=True, exist_ok=True)
    (UNITS / f"{JOB}.service").write_text(service)
    (UNITS / f"{JOB}.timer").write_text(schedule)
    subprocess.run(["systemctl", "--user", "daemon-reload"], check=True)
    print(f"Unit {JOB} terpasang, belum aktif. Jadwal: {', '.join(SCHEDULE)} WITA.")
    print(f"Uji sekali: systemctl --user start {JOB}.service")
    print(f"Aktifkan:   systemctl --user enable --now {JOB}.timer")


def main():
    os.umask(0o077)
    STATE.mkdir(parents=True, exist_ok=True)
    record = STATE / "running.json"
    if sys.argv[1:] == ["--timer"]:
        return timer()
    if sys.argv[1:] == ["--briefing"]:
        return briefing(Path(json.loads(record.read_text())["release"]))
    if sys.argv[1:] == ["--restart"]:
        last = json.loads(record.read_text())
        sha, release = last["sha"], Path(last["release"])
    elif sys.argv[1:]:
        sys.exit(__doc__)
    else:
        sha, release = build()
    env = environment()
    service = listener(3101)
    old = listener(PORT)
    if old:
        stop(old)
    with open(STATE / "preview.log", "ab") as log:
        child = subprocess.Popen([NAME], executable=release / "grun-ai-office", cwd=release, env=env,
                                 stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True)
    config = None
    for _ in range(100):
        if child.poll() is not None:
            break
        try:
            config = json.load(urllib.request.urlopen(f"http://127.0.0.1:{PORT}/api/config", timeout=1))
            break
        except OSError:
            time.sleep(0.1)
    if not config:
        sys.exit(f"Preview tidak siap. Lihat {STATE / 'preview.log'}.")
    record.write_text(json.dumps({"sha": sha, "release": str(release), "pid": child.pid}))
    for old_release in STATE.glob("release-*"):
        if old_release != release:
            shutil.rmtree(old_release)
    print(f"Preview http://127.0.0.1:{PORT} · SHA {sha[:7]} · pid {child.pid} · model {config['model']}")
    if not config["configured"]:
        print(f"GPT-6 Luna belum dikonfigurasi. Isi GRUN_RUST_OPENAI_API_KEY di {LUNA_ENV} (mode 0600), lalu jalankan --restart.")
    print("Kirim ke Luna disetujui untuk:", env.get("GRUN_LUNA_APPROVED_SOURCES", "tidak ada sumber"))
    print("Layanan :3101", "tetap berjalan" if listener(3101) == service else "BERUBAH, periksa layanan", f"(pid {service})")


if __name__ == "__main__":
    main()
