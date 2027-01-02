#!/usr/bin/env python3
"""Briefing terjadwal GRÜN AI Office di Asus, untuk penyimpanan resmi preview :43102.

Setiap jadwal (08:05, 13:05, 19:05 WITA) selesai paling banyak satu kali. Job menunggu jaringan, membaca
sumber memakai rilis :43102 pada salinan kerja, lalu memindahkan hasilnya ke penyimpanan resmi. Percobaan
yang gagal tidak mengubah penyimpanan itu. Run yang terputus dilanjutkan saat WSL hidup lagi. Sesi Supabase
yang ditolak tidak dicoba berulang: jadwalnya menunggu login baru.

    python3 scripts/briefing_job.py --jalankan  dipanggil oleh systemd
    python3 scripts/briefing_job.py --status    jadwal terakhir, yang terlewat beserta sebabnya, dan asal setiap versi
    python3 scripts/briefing_job.py --pasang    pasang HEAD sebagai unit systemd tanpa menghentikan apa pun
"""

import fcntl
import hashlib
import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
from datetime import date, datetime, timedelta, timezone
from pathlib import Path
from urllib.parse import urlsplit

sys.dont_write_bytecode = True
import preview  # noqa: E402

JOB = "grun-briefing-preview"
UNITS = preview.HOME / ".config/systemd/user"
INSTALLED = preview.SERVICE / "briefing-job"
TASKS = preview.STATE / "tasks"
WORK = preview.STATE / "jadwal"
WITA = timezone(timedelta(hours=8))
# Pemuatan VHP teramati pukul 07:57, 12:57, dan 18:57 WITA. Jeda delapan menit memberi waktu selesai.
SCHEDULE = ("08:05", "13:05", "19:05")
LOAD_WINDOW = timedelta(hours=1)  # pemuatan untuk satu jadwal tidak lebih lama dari ini sebelum jadwalnya

READY_LIMIT, READY_PAUSE = 600, 10  # detik menunggu jaringan, dan jeda antarpemeriksaan
ATTEMPT_LIMIT = 180  # detik untuk satu pembacaan sumber
PAUSES = (60, 180)  # jeda sebelum percobaan kedua dan ketiga
MAX_FAILED_RUNS = 3  # systemd mengulang run yang gagal; sesudah ini menunggu jadwal berikutnya
LOCK_LIMIT = 120
KEEP_SLOTS = 60
KEEP_DAYS = 14  # masa simpan versi di rilis :43102
VERSION = re.compile(r"(\d{4}-\d{2}-\d{2})\.([1-9]\d*)\.json")


REFUSED = 77  # kode keluar rilis bila Supabase menolak sesinya
# Rilis lama hanya menulis kalimat ini, tanpa membedakan penolakan dari gangguan jaringan.
UNREFRESHED = "Refresh Supabase Auth gagal."


class Stopped(BaseException):
    """systemd atau WSL menghentikan job."""


class Refused(Exception):
    """Sesi sumber ditolak. Mengulang tidak menolong; yang memulihkannya login baru."""


def now():
    return datetime.now(WITA)


def log(text):
    print(text, flush=True)


def clock(at):
    return at.strftime("%d-%m-%Y %H:%M:%S WITA")


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    handle, partial = tempfile.mkstemp(dir=path.parent, prefix=".baru-")
    try:
        with os.fdopen(handle, "wb") as file:
            file.write(data)
            file.flush()
            os.fsync(file.fileno())
        os.replace(partial, path)
    except BaseException:
        os.unlink(partial)
        raise


class Book:
    """Catatan setiap jadwal: status, percobaan, dan versi yang dihasilkan. Tanpa angka bisnis."""

    def __init__(self):
        self.path = WORK / "catatan.json"
        self.slots = {}
        if self.path.exists():
            try:
                self.slots = json.loads(self.path.read_text())["jadwal"]
            except (ValueError, KeyError, TypeError):
                aside = self.path.with_name(f"catatan-rusak-{int(time.time())}.json")
                self.path.rename(aside)
                log(f"Catatan jadwal tidak terbaca. Disimpan sebagai {aside.name}, dan catatan baru dimulai.")

    def entry(self, slot):
        return self.slots.setdefault(slot.isoformat(timespec="minutes"), {"status": "baru", "gagal": 0, "riwayat": []})

    def mark(self, entry, status, detail=""):
        entry["status"] = status
        entry["riwayat"].append({"waktu": now().isoformat(timespec="seconds"), "status": status, **({"detail": detail} if detail else {})})
        self.save()

    def save(self):
        self.slots = dict(sorted(self.slots.items())[-KEEP_SLOTS:])
        write(self.path, json.dumps({"jadwal": self.slots}, ensure_ascii=False, indent=1).encode())


def latest_slot(at):
    """Jadwal terakhir yang sudah jatuh tempo."""
    slots = [datetime.fromisoformat(f"{at.date() - timedelta(days=back)}T{text}:00+08:00") for back in (0, 1) for text in SCHEDULE]
    return max(slot for slot in slots if slot <= at)


def flock(path, limit):
    """Kunci berkas, atau None bila masih dipegang proses lain setelah `limit` detik."""
    path.parent.mkdir(parents=True, exist_ok=True)
    handle = open(path, "a")
    deadline = time.monotonic() + limit
    while True:
        try:
            fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
            return handle
        except BlockingIOError:
            if time.monotonic() >= deadline:
                handle.close()
                return None
            time.sleep(0.2)


def session(env):
    """Penanda sesi Supabase di profil, tanpa isinya. Berganti hanya bila login atau refresh berhasil."""
    profile = Path(env["GRUN_SUPABASE_RO_PROFILE"]) if env.get("GRUN_SUPABASE_RO_PROFILE") else None
    return hashlib.sha256(profile.read_bytes()).hexdigest()[:16] if profile and profile.exists() else None


def hosts(env):
    """Alamat setiap sumber yang dibaca lewat jaringan. Hanya namanya yang masuk log."""
    found = {}
    profile = Path(env["GRUN_SUPABASE_RO_PROFILE"])
    url = re.search(r"^\s*(?:export\s+)?GRUN_SUPABASE_RO_URL=(.*)$", profile.read_text(), re.M) if profile.exists() else None
    if url:
        address = urlsplit(url.group(1).strip().strip("\"'"))
        found["Supabase"] = (address.hostname, address.port or 443)
    if env.get("WINDSOR_API_KEY"):
        found["Windsor.ai"] = ("connectors.windsor.ai", 443)
    if env.get("GRUN_SALES_CRM_SHEET"):
        found["Google Sheets"] = ("sheets.googleapis.com", 443)
    return found


def reachable(address):
    try:
        socket.create_connection(address, timeout=5).close()
        return True
    except OSError:
        return False


def wait_ready(sources):
    """Menunggu semua sumber terjangkau. Mengembalikan nama sumber yang masih putus saat batasnya lewat."""
    began = time.monotonic()
    waited = False
    while True:
        down = [name for name, address in sources.items() if not reachable(address)]
        if not down:
            if waited:
                log(f"Jaringan siap setelah {time.monotonic() - began:.0f} detik.")
            return []
        if time.monotonic() - began >= READY_LIMIT:
            return down
        if not waited:
            log(f"Menunggu jaringan: {', '.join(down)} belum terjangkau.")
            waited = True
        time.sleep(READY_PAUSE)


def versions(tasks):
    found = [match for path in (tasks / "briefings").glob("*.json") if (match := VERSION.fullmatch(path.name))]
    return sorted((match[1], int(match[2])) for match in found)


def load(tasks, version):
    stored = json.loads((tasks / "briefings" / f"{version[0]}.{version[1]}.json").read_text())
    if stored["briefing"]["id"] != f"{version[0]}.{version[1]}":
        raise ValueError(f"ID di dalam versi {version[0]}.{version[1]} berbeda dari nama berkasnya.")
    return stored


def files(tasks):
    return [path.relative_to(tasks) for folder in ("snapshots", "briefings") for path in sorted((tasks / folder).rglob("*.json"))]


def publish(work):
    """Memindahkan hasil yang berubah. Panggil dengan kunci briefing resmi terpasang."""
    for version in versions(work):
        if version in versions(TASKS) and load(work, version)["briefing"]["created_at"] != load(TASKS, version)["briefing"]["created_at"]:
            raise ValueError(f"Versi {version[0]}.{version[1]} sudah dipakai briefing lain. Tidak ada yang ditimpa.")
    for name in files(work):  # snapshot lebih dulu, supaya versi baru tidak pernah menunjuk angka yang belum ada
        data = (work / name).read_bytes()
        target = TASKS / name
        if not target.exists() or target.read_bytes() != data:
            write(target, data)
    kept, newest = set(versions(work)), versions(work)[-1][0]
    for version in versions(TASKS):
        if version not in kept and date.fromisoformat(version[0]) + timedelta(days=KEEP_DAYS) < date.fromisoformat(newest):
            (TASKS / "briefings" / f"{version[0]}.{version[1]}.json").unlink()  # sudah dibersihkan rilisnya


def read_sources(release, env, work):
    """Satu pembacaan pada salinan kerja. Mengembalikan (kode keluar, sesi gagal diperbarui); kodenya None bila waktunya habis."""
    child = subprocess.Popen([JOB, "--briefing-daily"], executable=release / "grun-ai-office", cwd=release,
                             env={**env, "TASK_DATA_DIR": str(work)}, stdin=subprocess.DEVNULL,
                             stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, start_new_session=True)
    try:
        out, _ = child.communicate(timeout=ATTEMPT_LIMIT)
        for line in out.splitlines():
            log(f"  {line}")
        return child.returncode, UNREFRESHED in out
    except subprocess.TimeoutExpired:
        return None, False
    finally:
        if child.poll() is None:
            os.killpg(child.pid, signal.SIGKILL)
            child.wait()


def attempt(release, env, slot, last, unrefreshed=False):
    """Mengembalikan (berhasil, keterangan, versi). Penyimpanan resmi hanya berubah bila hasilnya dipakai.

    `unrefreshed`: percobaan sebelumnya juga gagal memperbarui sesi. Dua kali berturut-turut dibaca sebagai ditolak."""
    lock = flock(TASKS / "briefings/.lock", LOCK_LIMIT)
    if not lock:
        return False, "penyimpanan briefing sedang dipakai proses lain", None
    with lock:
        work = WORK / "kerja"
        shutil.rmtree(work, ignore_errors=True)
        try:
            for name in files(TASKS):
                (work / name).parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(TASKS / name, work / name)
            work.mkdir(parents=True, exist_ok=True)
            before = versions(work)
            code, stale = read_sources(release, env, work)
            refused = code == REFUSED or (stale and unrefreshed)
            if code is None:
                return False, f"pembacaan sumber melewati {ATTEMPT_LIMIT} detik", None
            today = [version for version in versions(work) if version[0] == str(now().date())]
            if not today:
                return False, f"tidak ada briefing yang dihasilkan (kode {code})", None
            stored = load(work, today[-1])
            name = stored["briefing"]["id"]
            outcome = "versi baru" if today[-1] not in before else "isi tidak berubah"
            if code == 0:
                loaded = (stored.get("pick_up") or {}).get("loaded_at")
                fresh = not loaded or datetime.fromisoformat(loaded[:19] + loaded[-6:]) >= slot - LOAD_WINDOW
                if fresh or last:
                    publish(work)
                    return True, outcome + ("" if fresh else ", pemuatan VHP untuk jadwal ini belum ada"), name
                return False, "pemuatan VHP untuk jadwal ini belum ada", None
            if (last or refused) and stored.get("refresh_failed"):
                # Angka terakhir dipertahankan oleh rilisnya, dan papan menampilkan bahwa sumbernya gagal.
                publish(work)
                if refused:
                    raise Refused(f"sesi Supabase ditolak, menunggu login ulang; angka terakhir dipertahankan ({outcome})", name)
                return False, f"sebagian sumber gagal dibaca, angka terakhir dipertahankan ({outcome})", name
            if stale:
                return False, UNREFRESHED.rstrip("."), None
            return False, "sebagian sumber gagal dibaca" if stored.get("refresh_failed") else f"rilis berhenti dengan kode {code}", None
        finally:
            shutil.rmtree(work, ignore_errors=True)


def work_on(book, entry, slot):
    label = f"Jadwal {slot:%H:%M}"
    release = Path(json.loads((preview.STATE / "running.json").read_text())["release"])
    env = preview.environment()
    sources = hosts(env)
    down = wait_ready(sources)
    if down and len(down) == len(sources):
        raise RuntimeError(f"jaringan tidak siap dalam {READY_LIMIT} detik, sumber tidak dibaca")
    total = len(PAUSES) + 1
    detail = ""
    for number in range(1, total + 1):
        if now().date() != slot.date():
            raise RuntimeError("tanggal WITA berganti sebelum jadwal ini selesai")
        try:
            done, detail, version = attempt(release, env, slot, number == total, detail == UNREFRESHED.rstrip("."))
        except Refused as refusal:
            detail, entry["versi"] = refusal.args
            entry["sesi"] = session(env)
            log(f"{label}, percobaan {number} dari {total}: {detail}.")
            raise Refused(detail) from None
        log(f"{label}, percobaan {number} dari {total}: {detail}.")
        if version:
            entry["versi"] = version
        if done:
            failures = entry["gagal"] + number - 1
            entry["percobaan"] = number
            book.mark(entry, "selesai", detail)
            log(f"{label} selesai. Versi {version}, {detail}." + (f" Pulih setelah {failures} kegagalan." if failures else ""))
            return 0
        book.mark(entry, "berjalan", f"percobaan {number}: {detail}")
        if number < total:
            time.sleep(PAUSES[number - 1])
    raise RuntimeError(detail)


def run():
    lock = flock(WORK / ".lock", 0)
    if not lock:
        log("Run lain masih berjalan. Tidak ada yang dijalankan.")
        return 0
    with lock:
        slot = latest_slot(now())
        label = f"Jadwal {slot:%H:%M}"
        book = Book()
        # Kuncinya bebas, jadi run yang masih tercatat berjalan pasti sudah mati.
        for key, entry in book.slots.items():
            if entry["status"] == "berjalan":
                book.mark(entry, "terputus", "proses berhenti tanpa menutup catatannya")
                log(f"Run jadwal {key} terputus sebelum selesai.")
        shutil.rmtree(WORK / "kerja", ignore_errors=True)
        entry = book.entry(slot)
        if entry["status"] == "selesai":
            log(f"{label} sudah selesai dengan versi {entry.get('versi', '-')}. Tidak ada yang dijalankan.")
            return 0
        if slot.date() != now().date():
            if entry["status"] != "terlewat":
                book.mark(entry, "terlewat", "tanggalnya sudah berganti")
                log(f"{label} tanggal {slot:%d-%m-%Y} terlewat. Briefing berikutnya mengikuti jadwal hari ini.")
            return 0
        if entry["status"] == "ditolak":
            if entry.get("sesi") == session(preview.environment()):
                log(f"{label}: sesi Supabase masih ditolak. Tidak ada yang dicoba sampai login ulang.")
                return 0
            entry["gagal"] = 0
            log(f"{label}: sesi Supabase sudah diperbarui.")
        if entry["gagal"] >= MAX_FAILED_RUNS:
            log(f"{label} sudah gagal {entry['gagal']} kali. Menunggu jadwal berikutnya.")
            return 0
        resumed = entry["status"] == "terputus"
        late = int((now() - slot).total_seconds() // 60)
        book.mark(entry, "berjalan", f"mulai{' ulang setelah terputus' if resumed else ''}, {late} menit setelah jadwal")
        log(f"{label} mulai {clock(now())}{', melanjutkan run yang terputus' if resumed else ''}" + (f", terlambat {late} menit." if late else "."))
        try:
            return work_on(book, entry, slot)
        except Stopped:
            book.mark(entry, "terputus", "dihentikan systemd")
            log(f"{label} dihentikan sebelum selesai. Dilanjutkan saat WSL atau manajer pengguna hidup lagi.")
            return 143
        except Refused as refusal:
            entry["gagal"] += 1
            book.mark(entry, "ditolak", str(refusal))
            log(f"{label} berhenti: {refusal}. Sesudah login, jalankan: systemctl --user start {JOB}.service")
            return 1
        except Exception as error:  # apa pun sebabnya, jadwalnya harus tercatat gagal
            entry["gagal"] += 1
            book.mark(entry, "gagal", str(error))
            log(f"{label} gagal ({entry['gagal']} dari {MAX_FAILED_RUNS} run): {error}. Versi dan snapshot terakhir tetap dipakai.")
            return 1


def alive():
    """Rentang waktu WSL hidup menurut jurnal. Kosong bila jurnalnya tidak dapat dibaca."""
    out = subprocess.run(["journalctl", "--list-boots", "--no-pager"], text=True, capture_output=True, env={**os.environ, "LC_ALL": "C.UTF-8"}).stdout
    spans = [re.findall(r"\d{4}-\d\d-\d\d \d\d:\d\d:\d\d", line) for line in out.splitlines()]
    return [tuple(datetime.fromisoformat(text).astimezone(WITA) for text in span) for span in spans if len(span) == 2]


def absence(slot, spans=None):
    """Sebab satu jadwal tidak punya catatan: laptop mati bukan kegagalan job."""
    spans = alive() if spans is None else spans
    if not spans or any(start <= slot <= end for start, end in spans):
        return "belum tercatat"
    ended = max((end for _, end in spans if end < slot), default=None)
    began = min((start for start, _ in spans if start > slot), default=None)
    return "terlewat, WSL mati" + (f" sejak {ended:%d-%m %H:%M}" if ended else "") + (f" sampai {began:%d-%m %H:%M} WITA" if began else "")


def status():
    path = WORK / "catatan.json"
    slots = json.loads(path.read_text())["jadwal"] if path.exists() else {}
    if not slots:
        print("Belum ada jadwal yang tercatat.")
        return
    at, spans = now(), alive()
    due = [datetime.fromisoformat(f"{at.date() - timedelta(days=back)}T{text}:00+08:00") for back in (1, 0) for text in SCHEDULE]
    keys = {slot.isoformat(timespec="minutes") for slot in due if slot <= at and slot.isoformat(timespec="minutes") > min(slots)}
    for key in sorted(keys | set(sorted(slots)[-6:])):
        entry = slots.get(key)
        if entry is None:
            print(f"{key}  {absence(datetime.fromisoformat(key), spans)}")
            continue
        last = entry["riwayat"][-1]
        print(f"{key}  {entry['status']}  versi {entry.get('versi', '-')}  {last['waktu']}  {last.get('detail', '')}")
    # Versi milik jadwal yang mencatat "versi baru" tepat setelah versi itu dibuat, termasuk bila percobaannya gagal sebagian.
    made = [(datetime.fromisoformat(event["waktu"]), key) for key, entry in slots.items() for event in entry["riwayat"] if "versi baru" in event.get("detail", "")]
    print("\nAsal versi:")
    for version in [version for version in versions(TASKS) if version[0] >= str(at.date() - timedelta(days=1))]:
        text = load(TASKS, version)["briefing"]["created_at"]
        created = datetime.fromisoformat(text[:19] + text[-6:]).astimezone(WITA)
        slot = next((key for done, key in made if timedelta(0) <= done - created < timedelta(minutes=2)), None)
        origin = f"jadwal {slot[11:16]}" if slot else "di luar jadwal, dari kantor yang dibuka"
        print(f"{version[0]}.{version[1]}  dibuat {clock(created)}  {origin}")


def units(script):
    times = "\n".join(f"OnCalendar=*-*-* {at}:00 Asia/Makassar" for at in SCHEDULE)
    # Batas waktu unit melebihi semua tunggu dan percobaan di dalam job, jadi hanya menangkap job yang macet.
    return {f"{JOB}.service": f"""[Unit]
Description=GRÜN AI Office preview: briefing setelah pemuatan VHP
StartLimitIntervalSec=2h
StartLimitBurst=5

[Service]
Type=oneshot
ExecStart=/usr/bin/python3 {script} --jalankan
UMask=0077
TimeoutStartSec=40min
TimeoutStopSec=20s
Restart=on-failure
RestartSec=10min
""", f"{JOB}.timer": f"""[Unit]
Description=Jadwal briefing preview GRÜN AI Office (WITA)

[Timer]
{times}
Persistent=true
# Run yang terputus sudah tercatat terpicu, jadi tidak diulang oleh Persistent. Pemeriksaan ini melanjutkannya.
OnStartupSec=2min

[Install]
WantedBy=timers.target
"""}


def control(*args):
    return subprocess.run(["systemctl", "--user", *args], text=True, capture_output=True, check=True).stdout.strip()


def install():
    git = lambda *args: subprocess.check_output(["git", "-C", str(preview.ROOT), *args])
    if git("status", "--porcelain", "--untracked-files=no").strip():
        sys.exit("Ada perubahan yang belum di-commit. Job hanya dipasang dari commit.")
    sha = git("rev-parse", "--short=7", "HEAD").decode().strip()
    state = control("show", f"{JOB}.service", "-p", "ActiveState", "--value")
    if state not in ("inactive", "failed"):
        sys.exit(f"Job briefing sedang {state}. Tidak ada yang diubah. Pasang setelah selesai.")
    folder = INSTALLED / sha
    for name in ("preview.py", "briefing_job.py"):
        write(folder / name, git("show", f"HEAD:scripts/{name}"))
    wanted = units(folder / "briefing_job.py")
    # `verify` mengganti soket kontrol systemd di runtime dir-nya, jadi selalu memakai direktori sementara.
    with tempfile.TemporaryDirectory() as away:
        for name, text in wanted.items():
            Path(away, name).write_text(text)
        env = {"PATH": "/usr/bin:/bin", "HOME": away, "XDG_RUNTIME_DIR": away}
        check = subprocess.run(["systemd-analyze", "--user", "verify", *(f"{away}/{name}" for name in wanted)],
                               env=env, text=True, capture_output=True)
        problems = [line for line in check.stderr.splitlines() if JOB in line]
        if check.returncode or problems:
            sys.exit("Unit tidak lolos pemeriksaan. Tidak ada yang diubah.\n" + check.stderr)
    backup = INSTALLED / f"unit-sebelum-{sha}"
    for name in wanted:
        if (UNITS / name).exists() and not (backup / name).exists():
            write(backup / name, (UNITS / name).read_bytes())
    # Jadwal yang sudah diperiksa job lama dicatat selesai, supaya pemasangan tidak mengulangnya.
    book, slot = Book(), latest_slot(now())
    entry = book.entry(slot)
    today = [version for version in versions(TASKS) if version[0] == str(slot.date())]
    if entry["status"] == "baru" and today:
        stored = load(TASKS, today[-1])
        checked = stored["checked_at"]
        if not stored["refresh_failed"] and datetime.fromisoformat(checked[:19] + checked[-6:]) >= slot:
            entry["versi"] = stored["briefing"]["id"]
            book.mark(entry, "selesai", f"dijalankan unit sebelumnya, diperiksa {checked[:19]}")
    for name, text in wanted.items():
        write(UNITS / name, text.encode())
    control("daemon-reload")
    print(f"Job {sha} terpasang di {folder}. Unit lama: {backup}.")
    print("Timer:", control("show", f"{JOB}.timer", "-p", "ActiveState", "--value"))
    print(f"Bila belum aktif: systemctl --user enable --now {JOB}.timer")


def stop(*_):
    raise Stopped


def main():
    os.umask(0o077)
    match sys.argv[1:]:
        case ["--jalankan"]:
            signal.signal(signal.SIGTERM, stop)
            sys.exit(run())
        case ["--status"]:
            status()
        case ["--pasang"]:
            install()
        case _:
            sys.exit(__doc__)


if __name__ == "__main__":
    main()
