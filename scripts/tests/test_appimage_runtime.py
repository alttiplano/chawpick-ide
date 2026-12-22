import hashlib
import io
import json
import os
import tempfile
import unittest
from email.message import Message
from pathlib import Path
from unittest.mock import patch
from urllib.error import HTTPError

from scripts.linux import appimage_runtime as runtime


def failure(code, headers=None, body=b""):
    fields = Message()
    for key, value in (headers or {}).items():
        fields[key] = value
    return HTTPError(runtime.API, code, "error", fields, io.BytesIO(body))


def elf(machine):
    data = bytearray(64)
    data[:6] = b"\x7fELF\x02\x01"
    data[8:11] = b"AI\x02"
    data[18] = machine
    return bytes(data)


class RuntimeTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.path = Path(directory.name) / "runtime"
        self.payload = elf(62)
        self.asset = {
            "name": "runtime-x86_64",
            "digest": "sha256:" + hashlib.sha256(self.payload).hexdigest(),
            "browser_download_url": "https://github.com/example/runtime",
        }
        self.metadata = io.BytesIO(json.dumps({"assets": [self.asset]}).encode())
        self.open = self.enterContext(patch.object(runtime, "urlopen"))
        self.sleep = self.enterContext(patch.object(runtime.time, "sleep"))
        self.logs = self.enterContext(patch("sys.stderr", new_callable=io.StringIO))
        self.enterContext(patch.dict(os.environ, {"APPIMAGE_API_TOKEN": "fixture"}))

    def test_arm64_selects_only_its_own_runtime(self):
        payload = elf(183)
        arm = {
            "name": "runtime-aarch64",
            "browser_download_url": "https://github.com/example/arm",
            "digest": "sha256:" + hashlib.sha256(payload).hexdigest(),
        }
        metadata = json.dumps({"assets": [self.asset, arm]}).encode()
        self.open.side_effect = [io.BytesIO(metadata), io.BytesIO(payload)]
        runtime.fetch(self.path, "aarch64")
        self.assertEqual(self.open.call_args.args[0].full_url, arm["browser_download_url"])

    def test_correct_digest_cannot_hide_wrong_machine_or_runtime_type(self):
        for payload in [elf(183), elf(62).replace(b"AI\x02", b"AI\x01")]:
            asset = dict(self.asset, digest="sha256:" + hashlib.sha256(payload).hexdigest())
            metadata = json.dumps({"assets": [asset]}).encode()
            self.open.side_effect = [io.BytesIO(metadata), io.BytesIO(payload)]
            with self.assertRaisesRegex(SystemExit, "Type 2"):
                runtime.fetch(self.path, "x86_64")
            self.assertFalse(self.path.exists())

    def test_missing_arm64_does_not_fall_back_to_x64(self):
        self.open.side_effect = [self.metadata]
        with self.assertRaisesRegex(SystemExit, "runtime-aarch64"):
            runtime.fetch(self.path, "aarch64")
        self.open.assert_called_once()
        self.assertFalse(self.path.exists())

    def test_unknown_architecture_stops_before_download(self):
        with self.assertRaisesRegex(SystemExit, "Unsupported"):
            runtime.fetch(self.path, "armhf")
        self.open.assert_not_called()

    def test_token_only_on_initial_metadata_request(self):
        self.open.side_effect = [self.metadata, io.BytesIO(self.payload)]
        self.assertEqual(runtime.fetch(self.path, "x86_64"), self.asset["digest"])
        self.assertEqual(self.path.read_bytes(), self.payload)
        api, asset = [call.args[0] for call in self.open.call_args_list]
        self.assertEqual(api.get_header("Authorization"), "Bearer fixture")
        self.assertNotIn("Authorization", api.headers)
        self.assertFalse(asset.has_header("Authorization"))
        self.assertNotIn("fixture", self.logs.getvalue())

    def test_local_build_without_token_and_transient_download(self):
        del os.environ["APPIMAGE_API_TOKEN"]
        self.open.side_effect = [self.metadata, failure(503), TimeoutError(), io.BytesIO(self.payload)]
        runtime.fetch(self.path, "x86_64")
        self.assertFalse(self.open.call_args_list[0].args[0].has_header("Authorization"))
        self.assertEqual(self.sleep.call_count, 2)
        self.assertIn("runtime-x86_64: HTTP 503", self.logs.getvalue())

    def test_rate_limited_then_successful(self):
        self.open.side_effect = [failure(403, {"Retry-After": "9"}), self.metadata, io.BytesIO(self.payload)]
        runtime.fetch(self.path, "x86_64")
        self.sleep.assert_called_once_with(9)

    def test_long_reset_stops_without_retrying_early(self):
        self.open.side_effect = failure(403, {"X-RateLimit-Remaining": "0", "X-RateLimit-Reset": "500"})
        with patch.object(runtime.time, "time", return_value=100):
            with self.assertRaisesRegex(SystemExit, "quota exhausted"):
                runtime.fetch(self.path, "x86_64")
        self.sleep.assert_not_called()

    def test_unexplained_denial_stops(self):
        self.open.side_effect = failure(403, body=b"denied")
        with self.assertRaisesRegex(SystemExit, "release metadata: HTTP 403"):
            runtime.fetch(self.path, "x86_64")
        self.sleep.assert_not_called()

    def test_secondary_limit_is_bounded(self):
        self.open.side_effect = [failure(403, body=b"secondary rate limit") for _ in range(3)]
        with self.assertRaisesRegex(SystemExit, "HTTP 403"):
            runtime.fetch(self.path, "x86_64")
        self.assertEqual([call.args[0] for call in self.sleep.call_args_list], [60, 120])

    def test_corrupt_runtime_is_never_written(self):
        self.open.side_effect = [self.metadata, io.BytesIO(b"wrong")]
        with self.assertRaisesRegex(SystemExit, "SHA-256 mismatch"):
            runtime.fetch(self.path, "x86_64")
        self.assertFalse(self.path.exists())


if __name__ == "__main__":
    unittest.main()
