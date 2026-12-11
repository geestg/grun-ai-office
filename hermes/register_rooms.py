"""Register two existing GRÜN homes with Hermes' native profile roster."""
import argparse
import os
from pathlib import Path
import tempfile

from hermes_yaml import roundtrip_yaml

ROOMS = {"sales-marketing": "Sales & Marketing", "operations-performance": "Operations & Performance"}


def update_yaml(path, update):
    yaml = roundtrip_yaml()
    previous = path.read_text(encoding="utf-8") if path.is_file() else ""
    data = yaml.load(previous) if previous else {}
    if not isinstance(data, dict):
        raise ValueError(f"Expected a mapping in {path}")
    if not update(data):
        return
    with tempfile.NamedTemporaryFile("w", encoding="utf-8", dir=path.parent, delete=False) as fp:
        yaml.dump(data, fp)
        temporary = Path(fp.name)
    os.replace(temporary, path)


def set_value(data, key, value):
    if data.get(key) == value:
        return False
    data[key] = value
    return True


def register(state, default):
    state = state.resolve()
    homes = {room: state / room for room in ROOMS}
    other = next(room for room in ROOMS if room != default)
    primary = homes[default]
    if homes[other].resolve() == primary.resolve():
        raise ValueError("The two rooms must have distinct home directories")
    for home in homes.values():
        if not (home / "config.yaml").is_file() or not (home / "SOUL.md").is_file():
            raise ValueError(f"Missing room configuration in {home}")

    link = primary / "profiles" / other
    reverse = homes[other] / "profiles" / default
    if reverse.is_symlink() and reverse.resolve() == primary.resolve():
        raise ValueError(f"This state directory already uses {other} as its dashboard default")
    if (link.is_symlink() or link.exists()) and (
        not link.is_symlink() or link.resolve() != homes[other].resolve()
    ):
        raise ValueError(f"Existing Hermes profile conflicts with {link}")

    for room, home in homes.items():
        update_yaml(home / "profile.yaml", lambda data: set_value(data, "display_name", ROOMS[room]))
    update_yaml(primary / "config.yaml", lambda data: set_value(
        data.setdefault("gateway", {}), "multiplex_profiles", True
    ))
    if not link.is_symlink():
        link.parent.mkdir(mode=0o700, exist_ok=True)
        link.symlink_to(homes[other], target_is_directory=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("state", type=Path)
    parser.add_argument("default", choices=ROOMS)
    args = parser.parse_args()
    os.umask(0o077)
    register(args.state, args.default)
