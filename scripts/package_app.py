import json
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def brand(key):
    source = (ROOT / "crates/brand/src/lib.rs").read_text(encoding="utf-8")
    return re.search(rf'^pub const {key}: &str = "([^"]+)";$', source, re.M).group(1)


def app_metadata():
    machine = brand("MACHINE_NAME")
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=ROOT
    ))
    version, = [item["version"] for item in metadata["packages"] if item["name"] == machine]
    return machine, brand("DISPLAY_NAME"), version, Path(metadata["target_directory"])
