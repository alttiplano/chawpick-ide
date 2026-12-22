"""Simulate GitHub responses. Never trigger a real retry."""

import unittest
from unittest.mock import patch

from scripts import retry_ci
from scripts.release import publish


class Recovery(unittest.TestCase):
    def setUp(self):
        self.repo = "owner/ide"
        self.head = {"sha": "a" * 40, "repo": {"full_name": self.repo}}
        self.run = dict(id=7, path=".github/workflows/ci.yml", status="completed", conclusion="failure",
                        head_sha=self.head["sha"], head_branch="feature/test", event="pull_request",
                        head_repository=self.head["repo"], run_attempt=1)
        self.prs = [{"head": self.head}]
        self.job = dict(id=4, name="native / macos apple silicon", conclusion="cancelled",
                        runner_name="", steps=[])
        self.jobs = [self.job, dict(name="gate", conclusion="success")]
        self.message = retry_ci.NO_RUNNER
        self.posts = []

    def api(self, path, method="GET"):
        if method == "POST":
            self.posts.append(path)
        elif path == "actions/runs/7":
            return self.run
        elif path == "pulls?state=open&head=owner%3Afeature%2Ftest":
            return self.prs
        elif path == "git/ref/heads/main":
            return {"object": {"sha": self.head["sha"]}}
        elif path == "actions/runs/7/jobs?per_page=100":
            return {"total_count": len(self.jobs), "jobs": self.jobs}
        elif path in ("check-runs/4/annotations", "check-runs/5/annotations"):
            return [{"message": self.message}]
        else:
            self.fail(path)

    def test_single_job_and_dependents(self):
        retry_ci.retry(self.api, self.repo, 7)
        self.assertEqual(self.posts, ["actions/jobs/4/rerun"])

    def test_multiple_shortages_on_main(self):
        self.run.update(event="push", head_branch="main")
        self.jobs.append(self.job | {"id": 5})
        self.jobs[1]["conclusion"] = "failure"
        retry_ci.retry(self.api, self.repo, 7)
        self.assertEqual(self.posts, ["actions/runs/7/rerun-failed-jobs"])

    def test_ignore_other_causes(self):
        self.jobs.append(dict(name="test", conclusion="failure"))
        retry_ci.retry(self.api, self.repo, 7)
        self.jobs.pop()
        for field, value in [("runner_name", "runner"), ("steps", ["checkout"]), ("conclusion", "failure")]:
            self.jobs[0] = self.job | {field: value}
            retry_ci.retry(self.api, self.repo, 7)
        self.jobs[0] = self.job
        self.message = "Manually cancelled"
        retry_ci.retry(self.api, self.repo, 7)
        self.assertFalse(self.posts)

    def test_no_repeat_fork_release_stale_or_cancelled_run(self):
        original = self.run
        for field, value in [("run_attempt", 2), ("head_sha", "old"), ("conclusion", "cancelled"),
                             ("path", ".github/workflows/release.yml"), ("event", "workflow_dispatch"),
                             ("head_repository", {"full_name": "another/ide"})]:
            self.run = original | {field: value}
            retry_ci.retry(self.api, self.repo, 7)
        self.run = original
        self.prs = []
        retry_ci.retry(self.api, self.repo, 7)
        self.assertFalse(self.posts)

    @patch("scripts.release.publish.time.sleep")
    def test_release_waits_only_for_a_verified_retry(self, sleep):
        self.run.update(event="push", head_branch="main")
        responses = [self.run, self.run | dict(status="queued", run_attempt=2),
                     self.run | dict(conclusion="success", run_attempt=2)]

        def read(path):
            if path.startswith("actions/workflows/"):
                return {"workflow_runs": [responses.pop(0) if responses else self.run]}
            return self.api(path)

        with patch.object(publish, "api", read):
            publish.check_ci(self.head["sha"], wait=True)
            self.assertEqual(sleep.call_count, 2)
            sleep.reset_mock()
            with self.assertRaises(ValueError):
                publish.check_ci(self.head["sha"], wait=True)
            self.assertEqual(sleep.call_count, 12)
            sleep.reset_mock()
            for status in (1, 2):
                self.run["run_attempt"] = status
                self.message = "build error"
                with self.assertRaises(ValueError):
                    publish.check_ci(self.head["sha"], wait=True)
            sleep.assert_not_called()


if __name__ == "__main__":
    unittest.main()
