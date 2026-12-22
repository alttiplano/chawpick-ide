"""Restore the reviewed build input outside the checkout. Cargo verifies the pinned digest."""
import base64
import os
from pathlib import Path
from tempfile import mkdtemp


def restore(temp, encoded):
    if not encoded:
        raise ValueError("Missing Windows x64 release voice catalog")
    data = base64.b64decode(encoded, validate=True)
    root = Path(mkdtemp(prefix="voice-", dir=temp))
    folder = root / "windows-x86_64-msvc"
    folder.mkdir()
    (folder / "catalog.json").write_bytes(data)
    return root


if __name__ == "__main__":
    root = restore(os.environ["RUNNER_TEMP"], os.environ.pop("VOICE_WINDOWS_X64", ""))
    with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as env:
        print(f"CHAWPICK_VOICE_CATALOGS={root}", file=env)
