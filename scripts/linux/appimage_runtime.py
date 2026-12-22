import hashlib
import json
import os
import re
import sys
import time
from http.client import IncompleteRead
from pathlib import Path
from urllib.error import HTTPError, URLError
from urllib.request import Request, urlopen

from scripts.check_native import matches_header

API = "https://api.github.com/repos/AppImage/type2-runtime/releases/tags/continuous"
ATTEMPTS = 3
MAX_WAIT = 120


def retry_delay(error, attempt):
    headers = error.headers
    retry = headers.get("Retry-After", "")
    remaining = headers.get("X-RateLimit-Remaining")
    if error.code == 403 and not retry and remaining != "0":
        if b"rate limit" not in error.read(4096).lower():
            return None
    elif error.code not in (403, 408, 429, 500, 502, 503, 504):
        return None

    if retry:
        return int(retry) if retry.isdecimal() else None
    if remaining == "0":
        reset = headers.get("X-RateLimit-Reset", "")
        return max(1, int(reset) - int(time.time()) + 1) if reset.isdecimal() else None
    return (60 if error.code in (403, 429) else 2) * 2 ** (attempt - 1)


def download(request, label):
    for attempt in range(1, ATTEMPTS + 1):
        print(f"AppImage {label}: attempt {attempt}/{ATTEMPTS}", file=sys.stderr)
        try:
            with urlopen(request, timeout=45) as response:
                return response.read()
        except HTTPError as error:
            with error:
                delay = retry_delay(error, attempt)
                reason = f"HTTP {error.code}"
                if error.headers.get("X-RateLimit-Remaining") == "0":
                    reason += " (GitHub API quota exhausted)"
        except (URLError, ConnectionError, TimeoutError, IncompleteRead) as error:
            delay = 2 ** attempt
            reason = type(getattr(error, "reason", error)).__name__

        if delay is None or attempt == ATTEMPTS:
            raise SystemExit(f"AppImage {label}: {reason}, stopping")
        if delay > MAX_WAIT:
            raise SystemExit(f"AppImage {label}: {reason}, retry in {delay}s exceeds wait limit")
        print(f"AppImage {label}: {reason}, retrying in {delay}s", file=sys.stderr)
        time.sleep(delay)


def fetch(destination, arch):
    if arch not in ("x86_64", "aarch64"):
        raise SystemExit(f"Unsupported AppImage architecture: {arch}")
    asset_name = f"runtime-{arch}"
    request = Request(API)
    token = os.environ.get("APPIMAGE_API_TOKEN")
    if token:
        request.add_unredirected_header("Authorization", f"Bearer {token}")
    metadata = download(request, "release metadata")
    try:
        assets = json.loads(metadata)["assets"]
        asset = next(item for item in assets if item["name"] == asset_name)
        digest = asset["digest"]
        url = asset["browser_download_url"]
        if not re.fullmatch(r"sha256:[a-f0-9]{64}", digest) or not url.startswith("https://github.com/"):
            raise ValueError
    except (ValueError, KeyError, TypeError, StopIteration, AttributeError):
        raise SystemExit(f"AppImage release metadata: missing or invalid {asset_name} asset") from None

    runtime = download(Request(url), asset_name)
    if "sha256:" + hashlib.sha256(runtime).hexdigest() != digest:
        raise SystemExit(f"AppImage {asset_name}: SHA-256 mismatch")
    if runtime[8:11] != b"AI\x02" or not matches_header(runtime, f"{arch}-unknown-linux-gnu"):
        raise SystemExit(f"AppImage {asset_name}: expected a native Type 2 runtime")
    destination.write_bytes(runtime)
    return digest


if __name__ == "__main__":
    print(fetch(Path(sys.argv[1]), sys.argv[2]))
