#!/usr/bin/env python3
"""Konektor VHP langsung di Asus: kredensial, pilot, penarikan, dan rekonsiliasi. Terpisah dari briefing.

    python3 scripts/vhp.py --isi [uluwatu|collective]      isi kredensial. Password tidak tampil di layar
    python3 scripts/vhp.py --status                        keadaan akun, sesi, dan simpanan, tanpa request
    python3 scripts/vhp.py --cek AKUN                      autentikasi saja
    python3 scripts/vhp.py --pilot AKUN ENDPOINT TANGGAL [AKHIR]
    python3 scripts/vhp.py --tarik AKUN ENDPOINT TANGGAL [AKHIR]
    python3 scripts/vhp.py --rekonsiliasi TANGGAL          bandingkan dengan snapshot Supabase
    python3 scripts/vhp.py --sinkron                       satu putaran untuk endpoint yang lolos pilot
    python3 scripts/vhp.py --rencana                       apa yang akan ditarik dan berapa requestnya, tanpa request
    python3 scripts/vhp.py --jadwal                        putaran terjadwal: rencana saja sampai G2 dan G3 tercatat
    python3 scripts/vhp.py --izinkan G2 TANGGAL RUJUKAN REQUEST_PER_HARI
    python3 scripts/vhp.py --izinkan G3 TANGGAL RUJUKAN    catat keputusan pemilik data, misalnya tautan balasannya
    python3 scripts/vhp.py --tahap 1|2|3                   Uluwatu, lalu Collective, lalu laporan kamar
    python3 scripts/vhp.py --cabut                         kembali ke dry-run
    python3 scripts/vhp.py --pasang                        pasang jadwal dari HEAD dan aktifkan

ENDPOINT: rsvList, inhouseGuestList, historyOOO, foJournal. TANGGAL: YYYY-MM-DD.
"""

import fcntl
import getpass
import json
import os
import re
import subprocess
import sys
import tempfile
import warnings
from datetime import date
from pathlib import Path

ACCOUNTS = ("uluwatu", "collective")
PROFILE = Path.home() / ".config/grun-ai-office/vhp.env"
PERMITS = PROFILE.with_name("vhp-izin.json")
STATE = Path.home() / ".local/state/grun-ai-office"
DATA = STATE / "vhp"
OFFICIAL_TASKS = STATE / "preview/tasks"  # hanya dibaca, untuk rekonsiliasi
UNITS = Path.home() / ".config/systemd/user"
JOB = "grun-vhp-pull"
HERE = Path(__file__).resolve().parent
# Sama dengan pemeriksaan di backend: kredensial hanya dikirim ke server VHP lewat HTTPS.
BASE_URL = re.compile(r"https://[A-Za-z0-9.-]+\.vhp-node\d+\.com(:\d+)?/[A-Za-z0-9/_-]*rest/vhp")


def write(path, data, mode=0o600):
    path.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    handle, partial = tempfile.mkstemp(dir=path.parent, prefix=".baru-")
    try:
        with os.fdopen(handle, "wb") as file:
            file.write(data)
            file.flush()
            os.fsync(file.fileno())
        os.chmod(partial, mode)
        os.replace(partial, path)
    except BaseException:
        os.unlink(partial)
        raise


def load():
    if not PROFILE.exists() and not PROFILE.is_symlink():
        return {}
    if PROFILE.is_symlink() or PROFILE.stat().st_mode & 0o777 != 0o600:
        sys.exit(f"{PROFILE} harus berkas biasa bermode 0600. Tidak ada yang diubah.")
    values = {}
    for line in PROFILE.read_text().splitlines():
        name, found, value = line.strip().partition("=")
        if found and not name.startswith("#"):
            values[name.strip()] = json.loads(value) if value.startswith('"') else value
    return values


def fill(accounts):
    """Enter tanpa isi mempertahankan nilai lama. Nilai baru tidak pernah dicetak."""
    PROFILE.parent.mkdir(parents=True, exist_ok=True, mode=0o700)
    if PROFILE.parent.stat().st_mode & 0o077:
        sys.exit(f"{PROFILE.parent} harus privat (0700). Tidak ada yang diubah.")
    lock = os.open(PROFILE.with_name("vhp.env.lock"), os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW, 0o600)
    fcntl.flock(lock, fcntl.LOCK_EX)
    values = load()
    with warnings.catch_warnings():
        # Tanpa terminal, getpass akan menampilkan ketikan. Itu dianggap gagal.
        warnings.simplefilter("error", getpass.GetPassWarning)
        for account in accounts:
            name = lambda part: f"VHP_{account.upper()}_{part}"
            print(f"\nAkun VHP {account}. Enter mempertahankan nilai yang sudah ada.")
            old = values.get(name("BASE_URL"), "")
            url = input(f"Base URL{f' [{old}]' if old else ''}: ").strip().rstrip("/") or old
            if not BASE_URL.fullmatch(url):
                sys.exit("Base URL harus HTTPS ke server vhp-node resmi dan berakhir dengan /rest/vhp. Tidak ada yang diubah.")
            values[name("BASE_URL")] = url
            for part, prompt in (("USERNAME", "Username"), ("PASSWORD", "Password")):
                kept = " (sudah terisi)" if values.get(name(part)) else ""
                value = getpass.getpass(f"{prompt}{kept}, tersembunyi: ") or values.get(name(part), "")
                if not value or not value.isprintable():
                    sys.exit(f"{prompt} kosong atau memuat karakter kontrol. Tidak ada yang diubah.")
                values[name(part)] = value
    text = "# Rahasia. Diisi lewat scripts/vhp.py --isi. Jangan disalin ke repo atau percakapan.\n"
    write(PROFILE, (text + "".join(f"{name}={json.dumps(values[name], ensure_ascii=False)}\n" for name in sorted(values))).encode())
    print(f"\nTersimpan di {PROFILE} (0600). Berikutnya: python3 scripts/vhp.py --cek {accounts[0]}")


def binary():
    for path in (HERE / "grun-ai-office", HERE.parent / "backend/target/release/grun-ai-office", HERE.parent / "backend/target/debug/grun-ai-office"):
        if path.exists():
            return path
    sys.exit("Backend belum dibangun. Jalankan: cargo build --release --manifest-path backend/Cargo.toml")


def backend(*args):
    env = {"PATH": "/usr/bin:/bin", "HOME": str(Path.home()), "GRUN_VHP_ENV_FILE": str(PROFILE),
           "GRUN_VHP_DATA_DIR": str(DATA), "TASK_DATA_DIR": str(OFFICIAL_TASKS)}
    sys.stdout.flush()
    return subprocess.run([str(binary()), *args], env=env, cwd=HERE).returncode


def permits():
    return json.loads(PERMITS.read_text()) if PERMITS.exists() else {}


def record(values):
    write(PERMITS, json.dumps(values, ensure_ascii=False, indent=2).encode())
    sys.exit(backend("--vhp-plan"))


def allow(name, day, reference, limit=None):
    """Mencatat keputusan, bukan memberikannya. Backend memeriksa ulang isinya di setiap putaran."""
    try:
        date.fromisoformat(day)
        limit = int(limit) if name == "G2" else None
    except (TypeError, ValueError):
        sys.exit("G2 membutuhkan tanggal YYYY-MM-DD, rujukan, dan batas request per hari. G3 membutuhkan tanggal dan rujukan. Tidak ada yang diubah.")
    if not reference.strip() or (limit is not None and limit < 1):
        sys.exit("Rujukan tidak boleh kosong dan batas request sedikitnya 1. Tidak ada yang diubah.")
    grant = {"tanggal": day, "rujukan": reference.strip()}
    record(permits() | {name: grant | ({"request_per_hari": limit} if limit else {})})


def units(script):
    # Sekali sehari dan jauh dari briefing 08:05, 13:05, dan 19:05. Frekuensinya menunggu tarif dan batas dari VHP.
    return {f"{JOB}.service": f"""[Unit]
Description=GRÜN AI Office preview: tarik agregat VHP langsung

[Service]
Type=oneshot
ExecStart=/usr/bin/python3 {script} --jadwal
UMask=0077
Nice=10
TimeoutStartSec=30min
""", f"{JOB}.timer": """[Unit]
Description=Jadwal penarikan VHP langsung (WITA), mode preview

[Timer]
OnCalendar=*-*-* 06:20:00 Asia/Makassar
Persistent=true

[Install]
WantedBy=timers.target
"""}


def install(job=JOB, home=STATE / "vhp-job", script="vhp.py", units=units, beside=()):
    """Satu jadwal dari HEAD: skrip, skrip yang ikut dipakainya, dan biner yang dibangun dari commit yang sama."""
    root = HERE.parent
    git = lambda *args: subprocess.check_output(["git", "-C", str(root), *args])
    if git("status", "--porcelain", "--untracked-files=no").strip():
        sys.exit("Ada perubahan yang belum di-commit. Jadwal hanya disiapkan dari commit.")
    sha = git("rev-parse", "--short=7", "HEAD").decode().strip()
    subprocess.run(["cargo", "build", "--release", "--quiet", "--manifest-path", str(root / "backend/Cargo.toml")], check=True)
    folder = home / sha
    for name in (script, *beside):
        write(folder / name, git("show", f"HEAD:scripts/{name}"))
    write(folder / "grun-ai-office", (root / "backend/target/release/grun-ai-office").read_bytes(), 0o700)
    wanted = units(folder / script)
    # `verify` mengganti soket kontrol systemd di runtime dir-nya, jadi selalu memakai direktori sementara.
    with tempfile.TemporaryDirectory() as away:
        for name, text in wanted.items():
            Path(away, name).write_text(text)
        check = subprocess.run(["systemd-analyze", "--user", "verify", *(f"{away}/{name}" for name in wanted)],
                               env={"PATH": "/usr/bin:/bin", "HOME": away, "XDG_RUNTIME_DIR": away}, text=True, capture_output=True)
    if check.returncode or job in check.stderr:
        sys.exit("Unit tidak lolos pemeriksaan. Tidak ada yang dipasang.\n" + check.stderr)
    for name, text in wanted.items():
        write(UNITS / name, text.encode(), 0o644)
    subprocess.run(["systemctl", "--user", "daemon-reload"], check=True)
    subprocess.run(["systemctl", "--user", "enable", "--now", f"{job}.timer"], check=True)
    print(f"Jadwal {sha} aktif dari {folder}. Membatalkan: systemctl --user disable --now {job}.timer")
    sys.exit(subprocess.run([sys.executable, str(folder / script), "--rencana"]).returncode)


def main():
    os.umask(0o077)
    match sys.argv[1:]:
        case ["--isi", *names] if set(names) <= set(ACCOUNTS):
            try:
                fill(names or ACCOUNTS)
            except (getpass.GetPassWarning, EOFError, KeyboardInterrupt):
                sys.exit("\nPengisian dibatalkan. Jalankan dari terminal interaktif di Asus. Tidak ada yang diubah.")
        case ["--status"]:
            sys.exit(backend("--vhp-status"))
        case ["--cek", account]:
            sys.exit(backend("--vhp-check", account))
        case ["--pilot", *rest]:
            sys.exit(backend("--vhp-probe", *rest))
        case ["--tarik", *rest]:
            sys.exit(backend("--vhp-pull", *rest))
        case ["--rekonsiliasi", day]:
            sys.exit(backend("--vhp-reconcile", day))
        case ["--sinkron"]:
            sys.exit(backend("--vhp-sync"))
        case ["--rencana"]:
            sys.exit(backend("--vhp-plan"))
        case ["--jadwal"]:
            sys.exit(backend("--vhp-schedule"))
        case ["--izinkan", "G2", day, reference, limit]:
            allow("G2", day, reference, limit)
        case ["--izinkan", "G3", day, reference]:
            allow("G3", day, reference)
        case ["--tahap", "1" | "2" | "3" as stage]:
            record(permits() | {"tahap": int(stage)})
        case ["--cabut"]:
            PERMITS.unlink(missing_ok=True)
            sys.exit(backend("--vhp-plan"))
        case ["--pasang"]:
            install()
        case _:
            sys.exit(__doc__)


if __name__ == "__main__":
    main()
