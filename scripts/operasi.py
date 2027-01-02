#!/usr/bin/env python3
"""Operasi harian GRÜN AI Office di Asus: pemeriksaan, cadangan, dan pemulihan. Tanpa angka bisnis atau rahasia.

    python3 scripts/operasi.py                         periksa layanan, jadwal, kesegaran sumber, dan cadangan
    python3 scripts/operasi.py --siap-mulai-ulang      boleh tidaknya Windows dimulai ulang sekarang
    python3 scripts/operasi.py --setelah-mulai-ulang   bukti O1–O4 setelah Windows dimulai ulang
    python3 scripts/operasi.py --cadangkan             cadangkan penyimpanan, lalu uji hasilnya
    python3 scripts/operasi.py --uji [CADANGAN]        buka cadangan di folder sementara dan cocokkan isinya
    python3 scripts/operasi.py --pulihkan CADANGAN FOLDER_BARU
    python3 scripts/operasi.py --sandikan              salinan tersandi dari cadangan terakhir, siap dipindahkan (O5)
    python3 scripts/operasi.py --rutin                 dipanggil systemd: periksa, catat, cadangkan sekali sehari
    python3 scripts/operasi.py --pasang                pasang --rutin dari HEAD sebagai unit systemd

Tidak ada perintah di sini yang menghentikan layanan, menimpa penyimpanan, atau membuka halaman :43102.
Kredensial, sesi, dan PIN tidak ikut dicadangkan: setelah pindah mesin semuanya diisi ulang. Tidak ada perintah yang
mengirim cadangan keluar dari laptop ini.
"""

import hashlib
import json
import os
import re
import secrets
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.request
from contextlib import contextmanager
from datetime import datetime, timedelta
from pathlib import Path

sys.dont_write_bytecode = True
import briefing_job as job  # noqa: E402
import pemulihan  # noqa: E402
import preview  # noqa: E402

UNIT = "grun-operasi"
SERVICE = preview.SERVICE
BACKUPS = SERVICE / "cadangan"
SEALED = BACKUPS / "tersandi"
KEY = Path(os.environ.get("GRUN_KUNCI_CADANGAN") or preview.CONFIG / "cadangan.kunci")
CHECKS = SERVICE / "pemeriksaan"
INSTALLED = SERVICE / "operasi"
SCRIPTS = ("operasi.py", "briefing_job.py", "pemulihan.py", "preview.py")
SERVICES = ((3101, "layanan utama"), (43102, "briefing resmi"), (43112, "Coordinator Workspace"))
TIMERS = (f"{job.JOB}.timer", "grun-vhp-pull.timer", f"{UNIT}.timer")
# Yang tidak dapat dibuat ulang dari GitHub atau dari sumbernya.
STORED = ("preview/tasks", "preview/jadwal", "preview/running.json", "preview-workspace/tasks", "preview-workspace/running.json",
          "fixture-runtime-4eb331b/tasks", "vhp", "vhp-forecast.json", "google-hotels-2026-12-22")
KEEP_BACKUPS, KEEP_CHECKS, KEEP_SEALED = 14, 60, 3
BACKUP_AGE = timedelta(hours=20)
FREE_BYTES = 5 * 1024**3
HOTEL_DAYS = 7
LOGIN_TASK = "GRUN WSL otomatis"
POWERSHELL = "/mnt/c/Windows/System32/WindowsPowerShell/v1.0/powershell.exe"
FRESH_BOOT, SETTLE = 600, 180  # detik sejak WSL hidup, dan batas menunggu layanannya siap


def answers(port):
    """Konfigurasi publik saja. Membuka halaman briefing :43102 dapat menerbitkan versi baru."""
    try:
        with urllib.request.urlopen(f"http://127.0.0.1:{port}/api/config", timeout=5) as response:
            return response.status == 200
    except OSError:
        return False


def uptime():
    return float(Path("/proc/uptime").read_text().split()[0])


def settle():
    """Setelah WSL hidup, putaran susulan dapat mulai di detik yang sama dengan layanannya. Ditunggu, supaya layanan yang
    masih menyala tidak tercatat mati."""
    deadline = time.monotonic() + SETTLE
    while uptime() < FRESH_BOOT and time.monotonic() < deadline and not all(answers(port) for port, _ in SERVICES):
        time.sleep(3)


def control(*args):
    return subprocess.run(["systemctl", "--user", *args], text=True, capture_output=True).stdout.strip()


def age(text, at):
    return at - datetime.fromisoformat(text)


def days(delta):
    return f"{delta.days} hari" if delta.days else f"{int(delta.total_seconds() // 3600)} jam"


def hosts():
    for port, name in SERVICES:
        pid = preview.listener(port)
        yield ("layanan", f":{port} {name}", bool(pid) and answers(port), f"pid {pid}" if pid else "mati")


def schedules(at):
    for timer in TIMERS:
        state = control("show", timer, "-p", "LoadState", "-p", "ActiveState", "--value").split()
        detail = "belum terpasang" if state[:1] != ["loaded"] else "aktif" if state[1:] == ["active"] else "tidak aktif"
        yield ("jadwal", timer, detail == "aktif", detail)
    path = job.WORK / "catatan.json"
    slots = json.loads(path.read_text())["jadwal"] if path.exists() else {}
    due = job.latest_slot(at - timedelta(minutes=45))  # waktu untuk tiga percobaan
    entry = slots.get(due.isoformat(timespec="minutes"))
    state = entry["status"] if entry else job.absence(due)
    yield ("jadwal", f"briefing {due:%d-%m %H:%M} WITA", state == "selesai", state)


def prices_taken(today):
    """Pengambilan terbaru untuk malam yang belum lewat. Nama folder dan tanggal berkas hanya menyebut kapan disalin."""
    times = []
    for path in preview.HOTELS.glob("*.json"):
        if path.stem[-10:] < f"{today}":
            continue
        found = json.loads(path.read_text())["response"]["search_metadata"]
        times.append(datetime.fromisoformat((found.get("processed_at") or found["created_at"]).replace("Z", "+00:00")))
    return max(times).astimezone(job.WITA) if times else None


def sources(at):
    refused = preview.CONFIG / "supabase-ro.env.ditolak"
    yield ("sumber", "sesi Supabase", not refused.exists(), "ditolak, perlu login ulang" if refused.exists() else "tidak ada penolakan tercatat")
    known = job.versions(job.TASKS)
    if known:
        stored = job.load(job.TASKS, known[-1])
        checked = stored["checked_at"]
        since = age(checked[:19] + checked[-6:], at)
        failed = bool(stored["refresh_failed"])
        yield ("sumber", f"briefing {stored['briefing']['id']}", not failed and since < timedelta(hours=26),
               f"diperiksa {days(since)} lalu" + (", sebagian sumber gagal" if failed else ""))
    plan = SERVICE / "vhp/rencana.json"
    if plan.exists():
        found = json.loads(plan.read_text())
        waiting = found["menunggu"]
        for name, account in found["akun"].items():
            used, limit = account["terpakai_hari_ini"], account["batas_harian"]
            fresh = [item["umur_jam"] for item in account["kesegaran"].values() if not item["gagal"]]
            # Dry-run memang tidak menarik apa pun, jadi umurnya dilaporkan tanpa dianggap gangguan.
            healthy = used < limit and (found["mode"] != "aktif" or bool(fresh) and min(fresh) < 30)
            yield ("sumber", f"VHP {name}", healthy, f"{found['mode']}{', menunggu ' + ' dan '.join(item.split(':')[0] for item in waiting) if waiting else ''}, "
                   f"request {used}/{limit} hari ini dan {account['terpakai_bulan_ini']} bulan ini, pembacaan terakhir {min(fresh) if fresh else '-'} jam lalu")
    taken = prices_taken(at.astimezone(job.WITA).date())
    if not taken and any(preview.HOTELS.glob("*.json")):
        yield ("sumber", "harga Google Hotels", False, "tidak ada harga untuk malam ini dan seterusnya")
    if taken:
        plan = SERVICE / "google-hotels/rencana.json"
        found = json.loads(plan.read_text()) if plan.exists() else {"menunggu": ["P3"]}
        waiting = " Pengambilan terjadwal menunggu P3" if found["menunggu"] else f" Pencarian bulan ini {found['terpakai_bulan_ini']}/{found['batas_bulanan']}"
        yield ("sumber", "harga Google Hotels", (at - taken).days < HOTEL_DAYS, f"diambil {taken:%d-%m-%Y}, {days(at - taken)} lalu.{waiting}")


def windows_config():
    """Batas idle WSL berlaku bila .wslconfig lebih tua dari awal kernel WSL yang sedang berjalan."""
    for path in sorted(Path("/mnt/c/Users").glob("*/.wslconfig")):
        text = path.read_text(errors="replace")
        if "instanceIdleTimeout=-1" in text.replace(" ", "") and "vmIdleTimeout=-1" in text.replace(" ", ""):
            return path.stat().st_mtime < datetime.now().timestamp() - uptime()
    return None


def machine(at):
    applied = windows_config()
    yield ("mesin", "WSL tetap hidup tanpa terminal", applied is True, {True: "berlaku", False: "menunggu Windows dimulai ulang", None: "belum diatur"}[applied])
    for name, *_ in pemulihan.PREVIEWS:
        enabled = control("is-enabled", f"{name}.service") == "enabled"
        yield ("mesin", f"pemulihan {name}", enabled, "terpasang" if enabled else "belum terpasang")
    free = shutil.disk_usage(SERVICE).free
    yield ("mesin", "ruang penyimpanan", free > FREE_BYTES, f"{free // 1024**3} GB kosong")
    last = latest_backup()
    since = at - backup_time(last) if last else None
    yield ("mesin", "cadangan", since is not None and since < timedelta(hours=48), f"{last.name}, {days(since)} lalu" if last else "belum ada")


def check(at):
    """Bagian yang tidak dapat diperiksa dicatat sebagai temuan, supaya bagian lain dan cadangannya tetap berjalan."""
    out = []
    for part, rows in (("layanan", hosts()), ("jadwal", schedules(at)), ("sumber", sources(at)), ("mesin", machine(at))):
        try:
            for _, name, good, detail in rows:
                out.append({"bagian": part, "nama": name, "baik": good, "keterangan": detail})
        except (OSError, ValueError, KeyError, TypeError) as error:
            out.append({"bagian": part, "nama": f"pemeriksaan {part}", "baik": False, "keterangan": f"terhenti, catatannya tidak terbaca ({type(error).__name__})"})
    return out


def show(rows):
    for row in rows:
        print(f"{'baik ' if row['baik'] else 'CEK  '} {row['nama']}: {row['keterangan']}")
    bad = [row["nama"] for row in rows if not row["baik"]]
    print(f"\n{len(rows) - len(bad)} dari {len(rows)} baik." + (f" Perlu dicek: {', '.join(bad)}." if bad else ""))
    return not bad


def ready(at):
    """Mulai ulang Windows juga menghentikan :3101, jadi waktunya dipilih saat tidak ada pekerjaan."""
    reasons = []
    for unit in (f"{job.JOB}.service", "grun-vhp-pull.service", f"{UNIT}.service"):
        if control("show", unit, "-p", "ActiveState", "--value") == "activating":
            reasons.append(f"{unit} sedang berjalan")
    following = [datetime.fromisoformat(f"{at.date() + timedelta(days=ahead)}T{text}:00+08:00") for ahead in (0, 1) for text in job.SCHEDULE]
    upcoming = min(slot for slot in following if slot > at)
    if upcoming - at < timedelta(minutes=30):
        reasons.append(f"briefing {upcoming:%H:%M} WITA kurang dari 30 menit lagi")
    for tasks in {SERVICE / name for name in STORED if name.endswith("/tasks")}:
        for path in tasks.glob("*.json"):
            try:
                state = json.loads(path.read_text())["status"]["state"]
            except (ValueError, KeyError, TypeError):
                continue
            if state in ("TASK_STATE_SUBMITTED", "TASK_STATE_WORKING") and at.timestamp() - path.stat().st_mtime < 1800:
                reasons.append(f"ada tugas agen yang berjalan di {tasks.parent.name}")
                break
    print("Jangan mulai ulang sekarang: " + "; ".join(reasons) + "." if reasons
          else f"Aman untuk memulai ulang Windows sampai {upcoming - timedelta(minutes=30):%H:%M} WITA. Setelah masuk kembali: python3 scripts/operasi.py")
    return not reasons


def login_task():
    """(waktu, hasil) tugas login Windows, atau None bila belum terpasang atau Windows tidak dapat ditanya."""
    ask = f"$i = Get-ScheduledTaskInfo -TaskName '{LOGIN_TASK}' -ErrorAction Stop; '{{0:yyyy-MM-ddTHH:mm:sszzz}}|{{1}}' -f $i.LastRunTime, $i.LastTaskResult"
    try:
        out = subprocess.run([POWERSHELL, "-NoProfile", "-NonInteractive", "-Command", ask], text=True, capture_output=True, timeout=60, cwd="/mnt/c").stdout
        when, result = out.strip().split("|")
        return datetime.fromisoformat(when).astimezone(job.WITA), int(result)
    except (OSError, ValueError, subprocess.TimeoutExpired):
        return None


def restarted(at):
    """Bukti O1–O4 setelah Windows dimulai ulang. Hanya membaca."""
    settle()
    boot = at - timedelta(seconds=uptime())
    rows = check(at)
    for port, name in SERVICES:
        owners = set(re.findall(r"pid=(\d+)", subprocess.run(["ss", "-ltnpH", f"sport = :{port}"], text=True, capture_output=True).stdout))
        rows.append({"bagian": "mulai ulang", "nama": f"proses tunggal :{port}", "baik": len(owners) == 1, "keterangan": f"{len(owners)} proses"})
    task = login_task()
    started = task is not None and task[1] == 0 and abs(task[0] - boot) < timedelta(minutes=3)
    detail = ("belum terpasang atau tidak terbaca" if task is None
              else f"berjalan {task[0]:%d-%m %H:%M} WITA, hasil {task[1]}" + ("" if started else "; WSL sudah hidup lebih dulu, jadi belum membuktikan O4"))
    rows.append({"bagian": "mulai ulang", "nama": "WSL dinyalakan tugas login (O4)", "baik": started, "keterangan": detail})
    good = show(rows)
    print(f"WSL hidup sejak {boot:%d-%m-%Y %H:%M} WITA.\n"
          "Langkah terakhir untuk O3: tutup semua terminal WSL, tunggu dua menit, lalu buka http://localhost:43112.")
    return good


def backup_time(path):
    return datetime.strptime(path.name[:15], "%Y%m%d-%H%M%S").replace(tzinfo=job.WITA)


def backups():
    return sorted(BACKUPS.glob("[0-9]*-[0-9]*.tar.gz"))


def latest_backup():
    return (backups() or [None])[-1]


def digest(data):
    return hashlib.sha256(data).hexdigest()


def backup(at):
    BACKUPS.mkdir(parents=True, exist_ok=True, mode=0o700)
    target = BACKUPS / f"{at:%Y%m%d-%H%M%S}.tar.gz"
    with tempfile.TemporaryDirectory(dir=BACKUPS, prefix=".baru-") as work:
        copy, listed = Path(work, "isi"), {}
        for name in STORED:
            root = SERVICE / name
            for path in [root] if root.is_file() else sorted(item for item in root.rglob("*") if item.is_file() and not item.is_symlink()):
                # Berkas sementara dan kunci bukan isi. Yang hilang di tengah jalan sudah diganti versi barunya.
                if path.name.startswith(".") or path.suffix == ".lock":
                    continue
                try:
                    data = path.read_bytes()
                except FileNotFoundError:
                    continue
                inside = path.relative_to(SERVICE)
                job.write(copy / inside, data)
                listed[str(inside)] = digest(data)
        job.write(copy / "daftar.json", json.dumps({"dibuat": at.isoformat(timespec="seconds"), "berkas": listed}, indent=1).encode())
        packed = Path(work, "paket.tar.gz")
        with tarfile.open(packed, "w:gz") as archive:
            archive.add(copy, arcname=".")
        os.chmod(packed, 0o600)
        verify(packed)
        os.replace(packed, target)
    for old in backups()[:-KEEP_BACKUPS]:
        old.unlink()
    print(f"Cadangan {target.name}: {len(listed)} berkas, {target.stat().st_size // 1024} KB, isinya sudah dicocokkan.")
    return target


def unpack(archive, folder):
    with tarfile.open(archive, "r:gz") as packed:
        packed.extractall(folder, filter="data")
    listed = json.loads((folder / "daftar.json").read_text())["berkas"]
    found = {str(path.relative_to(folder)) for path in folder.rglob("*") if path.is_file()} - {"daftar.json"}
    wrong = sorted(found ^ set(listed)) + [name for name in found & set(listed) if digest((folder / name).read_bytes()) != listed[name]]
    if wrong:
        raise ValueError(f"{len(wrong)} berkas di cadangan berbeda dari daftarnya, misalnya {wrong[0]}.")
    return listed


def gpg(*args):
    """Direktori kunci sementara: hanya kalimat sandi di KEY yang dipakai, tanpa kunci pribadi pengguna."""
    with tempfile.TemporaryDirectory() as home:
        done = subprocess.run(["gpg", "--homedir", home, "--batch", "--yes", "--quiet", "--no-symkey-cache", "--pinentry-mode", "loopback",
                               "--passphrase-file", str(KEY), *map(str, args)], text=True, capture_output=True)
        subprocess.run(["gpgconf", "--homedir", home, "--kill", "all"], capture_output=True)
    if done.returncode:
        raise ValueError("Cadangan tersandi tidak dapat dibuat atau dibuka. Periksa kuncinya.")


@contextmanager
def opened(archive):
    """Cadangan biasa apa adanya, atau isi cadangan tersandi di folder sementara."""
    if archive.suffix != ".gpg":
        yield archive
        return
    with tempfile.TemporaryDirectory(dir=BACKUPS if BACKUPS.is_dir() else None, prefix=".buka-") as folder:
        plain = Path(folder, archive.stem)
        gpg("--output", plain, "--decrypt", archive)
        yield plain


def seal():
    """AES-256 dengan pemeriksaan keutuhan. Salinannya langsung dibuka lagi: yang tidak dapat dipulihkan tidak disimpan."""
    archive = latest_backup()
    if archive is None:
        sys.exit("Belum ada cadangan. Jalankan --cadangkan dulu.")
    fresh = not KEY.exists()
    if fresh:
        job.write(KEY, secrets.token_urlsafe(32).encode())
    SEALED.mkdir(parents=True, exist_ok=True, mode=0o700)
    target, partial = SEALED / f"{archive.name}.gpg", SEALED / f".baru-{archive.name}.gpg"
    try:
        gpg("--cipher-algo", "AES256", "--output", partial, "--symmetric", archive)
        with opened(partial) as plain:
            count = verify(plain)
        os.replace(partial, target)
    finally:
        partial.unlink(missing_ok=True)
    for old in sorted(SEALED.glob("[0-9]*.gpg"))[:-KEEP_SEALED]:
        old.unlink()
    print(f"{target}: {count} berkas, sudah dibuka kembali dan cocok. Belum dikirim ke mana pun.")
    if fresh:
        print(f"Kunci baru dibuat di {KEY}. Simpan salinannya di pengelola sandi: tanpa kunci itu cadangan ini tidak dapat dibuka.")


def verify(archive):
    """Cadangan yang belum pernah dibuka belum terbukti dapat dipulihkan."""
    with tempfile.TemporaryDirectory() as folder:
        listed = unpack(archive, Path(folder))
        broken = [name for name in listed if name.endswith(".json") and not parses(Path(folder, name))]
        if broken:
            raise ValueError(f"{len(broken)} berkas JSON di cadangan tidak terbaca, misalnya {broken[0]}.")
        return len(listed)


def parses(path):
    try:
        json.loads(path.read_text())
        return True
    except ValueError:
        return False


def restore(archive, folder):
    if folder.exists():
        sys.exit(f"{folder} sudah ada. Pemulihan hanya ke folder baru, supaya tidak menimpa penyimpanan.")
    folder.mkdir(parents=True, mode=0o700)
    print(f"{len(unpack(archive, folder))} berkas dipulihkan ke {folder} dan cocok dengan daftarnya.\n"
          "Penyimpanan yang dipakai layanan belum berubah. Langkah memindahkannya ada di docs/operasional.md.")


def routine(at):
    settle()
    rows = check(at)
    last = latest_backup()
    failed = None
    if last is None or at - backup_time(last) > BACKUP_AGE:
        try:
            backup(at)
            rows = [row for row in rows if row["nama"] != "cadangan"]
        except (OSError, ValueError, tarfile.TarError) as error:
            failed = str(error)
            print(f"Cadangan gagal: {failed}")
    job.write(CHECKS / f"{at:%Y%m%d-%H%M%S}.json", json.dumps({"waktu": at.isoformat(timespec="seconds"), "hasil": rows, "cadangan_gagal": failed}, ensure_ascii=False, indent=1).encode())
    for old in sorted(CHECKS.glob("*.json"))[:-KEEP_CHECKS]:
        old.unlink()
    show(rows)
    return failed is None  # temuan dicatat; unit hanya gagal bila cadangannya gagal


def units(script):
    return {f"{UNIT}.service": f"""[Unit]
Description=GRÜN AI Office: pemeriksaan dan cadangan

[Service]
Type=oneshot
ExecStart=/usr/bin/python3 {script} --rutin
UMask=0077
Nice=10
TimeoutStartSec=10min
""", f"{UNIT}.timer": """[Unit]
Description=Jadwal pemeriksaan dan cadangan GRÜN AI Office

[Timer]
# Lima menit setelah WSL hidup, saat layanan dan briefing susulan sudah berjalan, lalu setelah briefing siang.
OnStartupSec=5min
OnCalendar=*-*-* 13:45:00 Asia/Makassar
Persistent=true

[Install]
WantedBy=timers.target
"""}


def install():
    git = lambda *args: subprocess.check_output(["git", "-C", str(preview.ROOT), *args])
    if git("status", "--porcelain", "--untracked-files=no").strip():
        sys.exit("Ada perubahan yang belum di-commit. Unit hanya dipasang dari commit.")
    folder = INSTALLED / git("rev-parse", "--short=7", "HEAD").decode().strip()
    for name in SCRIPTS:
        job.write(folder / name, git("show", f"HEAD:scripts/{name}"))
    wanted = units(folder / "operasi.py")
    # `verify` mengganti soket kontrol systemd di runtime dir-nya, jadi selalu memakai direktori sementara.
    with tempfile.TemporaryDirectory() as away:
        for name, text in wanted.items():
            Path(away, name).write_text(text)
        result = subprocess.run(["systemd-analyze", "--user", "verify", *(f"{away}/{name}" for name in wanted)],
                                env={"PATH": "/usr/bin:/bin", "HOME": away, "XDG_RUNTIME_DIR": away}, text=True, capture_output=True)
    if result.returncode or UNIT in result.stderr:
        sys.exit("Unit tidak lolos pemeriksaan. Tidak ada yang dipasang.\n" + result.stderr)
    for name, text in wanted.items():
        job.write(job.UNITS / name, text.encode())
    job.control("daemon-reload")
    job.control("enable", "--now", f"{UNIT}.timer")
    print(f"{UNIT}.timer aktif dari {folder}. Membatalkan: systemctl --user disable --now {UNIT}.timer")


def main():
    os.umask(0o077)
    at = job.now()
    match sys.argv[1:]:
        case []:
            sys.exit(0 if show(check(at)) else 1)
        case ["--siap-mulai-ulang"]:
            sys.exit(0 if ready(at) else 1)
        case ["--setelah-mulai-ulang"]:
            sys.exit(0 if restarted(at) else 1)
        case ["--cadangkan"]:
            backup(at)
        case ["--uji", *rest] if len(rest) < 2:
            archive = Path(rest[0]) if rest else latest_backup()
            if archive is None:
                sys.exit("Belum ada cadangan.")
            with opened(archive) as plain:
                print(f"{archive.name}: {verify(plain)} berkas terbuka dan cocok dengan daftarnya.")
        case ["--sandikan"]:
            seal()
        case ["--pulihkan", archive, folder]:
            with opened(Path(archive)) as plain:
                restore(plain, Path(folder))
        case ["--rutin"]:
            sys.exit(0 if routine(at) else 1)
        case ["--pasang"]:
            install()
        case _:
            sys.exit(__doc__)


if __name__ == "__main__":
    main()
