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

import appimage_runtime as runtime


def failure(code, headers=None, body=b""):
    fields = Message()
    for key, value in (headers or {}).items():
        fields[key] = value
    return HTTPError(runtime.API, code, "error", fields, io.BytesIO(body))


class RuntimeTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.path = Path(directory.name) / "runtime"
        self.payload = b"runtime fixture"
        self.asset = {
            "name": runtime.ASSET,
            "digest": "sha256:" + hashlib.sha256(self.payload).hexdigest(),
            "browser_download_url": "https://github.com/example/runtime",
        }
        self.metadata = io.BytesIO(json.dumps({"assets": [self.asset]}).encode())
        self.open = self.enterContext(patch.object(runtime, "urlopen"))
        self.sleep = self.enterContext(patch.object(runtime.time, "sleep"))
        self.logs = self.enterContext(patch("sys.stderr", new_callable=io.StringIO))
        self.enterContext(patch.dict(os.environ, {"APPIMAGE_API_TOKEN": "fixture"}))

    def test_token_only_on_initial_metadata_request(self):
        self.open.side_effect = [self.metadata, io.BytesIO(self.payload)]
        self.assertEqual(runtime.fetch(self.path), self.asset["digest"])
        self.assertEqual(self.path.read_bytes(), self.payload)
        api, asset = [call.args[0] for call in self.open.call_args_list]
        self.assertEqual(api.get_header("Authorization"), "Bearer fixture")
        self.assertNotIn("Authorization", api.headers)
        self.assertFalse(asset.has_header("Authorization"))
        self.assertNotIn("fixture", self.logs.getvalue())

    def test_local_build_without_token_and_transient_download(self):
        del os.environ["APPIMAGE_API_TOKEN"]
        self.open.side_effect = [self.metadata, failure(503), TimeoutError(), io.BytesIO(self.payload)]
        runtime.fetch(self.path)
        self.assertFalse(self.open.call_args_list[0].args[0].has_header("Authorization"))
        self.assertEqual(self.sleep.call_count, 2)
        self.assertIn("runtime-x86_64: HTTP 503", self.logs.getvalue())

    def test_rate_limited_then_successful(self):
        self.open.side_effect = [failure(403, {"Retry-After": "9"}), self.metadata, io.BytesIO(self.payload)]
        runtime.fetch(self.path)
        self.sleep.assert_called_once_with(9)

    def test_long_reset_stops_without_retrying_early(self):
        self.open.side_effect = failure(403, {"X-RateLimit-Remaining": "0", "X-RateLimit-Reset": "500"})
        with patch.object(runtime.time, "time", return_value=100):
            with self.assertRaisesRegex(SystemExit, "quota exhausted"):
                runtime.fetch(self.path)
        self.sleep.assert_not_called()

    def test_unexplained_denial_stops(self):
        self.open.side_effect = failure(403, body=b"denied")
        with self.assertRaisesRegex(SystemExit, "release metadata: HTTP 403"):
            runtime.fetch(self.path)
        self.sleep.assert_not_called()

    def test_secondary_limit_is_bounded(self):
        self.open.side_effect = [failure(403, body=b"secondary rate limit") for _ in range(3)]
        with self.assertRaisesRegex(SystemExit, "HTTP 403"):
            runtime.fetch(self.path)
        self.assertEqual([call.args[0] for call in self.sleep.call_args_list], [60, 120])

    def test_corrupt_runtime_is_never_written(self):
        self.open.side_effect = [self.metadata, io.BytesIO(b"wrong")]
        with self.assertRaisesRegex(SystemExit, "SHA-256 mismatch"):
            runtime.fetch(self.path)
        self.assertFalse(self.path.exists())


if __name__ == "__main__":
    unittest.main()
