"""Retry a failed CI run once, exclusively for confirmed hosted runner shortages."""

import json
import os
import subprocess
from urllib.parse import urlencode

NO_RUNNER = "The job was not acquired by Runner of type hosted even after multiple attempts"


def unassigned_jobs(api, run_id):
    page = api(f"actions/runs/{run_id}/jobs?per_page=100")
    jobs = page["jobs"]
    if len(jobs) != page["total_count"]:
        return []
    missing = []
    for job in jobs:
        result = job["conclusion"]
        if result in ("success", "skipped"):
            continue
        if job["name"] == "gate" and result == "failure":
            continue  # Recomputed as a dependent job.
        if result != "cancelled" or job["runner_name"] or job["steps"]:
            return []
        annotations = api(f"check-runs/{job['id']}/annotations")
        if not any(note["message"] == NO_RUNNER for note in annotations):
            return []
        missing.append(job["id"])
    return missing


def retry(api, repo, run_id):
    run = api(f"actions/runs/{run_id}")
    if (run["path"] != ".github/workflows/ci.yml" or run["run_attempt"] != 1
            or run["status"] != "completed" or run["conclusion"] != "failure"
            or run["head_repository"]["full_name"] != repo):
        return
    if run["event"] == "pull_request":
        # workflow_run may omit pull_requests. Only retry a current, open same-repo PR.
        query = urlencode({"state": "open", "head": repo.split("/")[0] + ":" + run["head_branch"]})
        prs = api("pulls?" + query)
        if not any(pr["head"]["sha"] == run["head_sha"] and pr["head"]["repo"]["full_name"] == repo
                   for pr in prs):
            return
    elif run["event"] == "push" and run["head_branch"] == "main":
        if api("git/ref/heads/main")["object"]["sha"] != run["head_sha"]:
            return
    else:
        return
    missing = unassigned_jobs(api, run_id)
    if not missing:
        print("No isolated runner allocation failure. No retry.")
        return
    # Check again in case the owner started a manual rerun while we inspected the jobs.
    latest = api(f"actions/runs/{run_id}")
    if latest["run_attempt"] != 1 or latest["status"] != "completed":
        return
    print(f"Retrying unassigned jobs {missing} and their dependents.")
    if len(missing) == 1:
        api(f"actions/jobs/{missing[0]}/rerun", "POST")
    else:
        api(f"actions/runs/{run_id}/rerun-failed-jobs", "POST")


if __name__ == "__main__":
    repository = os.environ["GITHUB_REPOSITORY"]

    def request(path, method="GET"):
        data = subprocess.check_output(["gh", "api", "--method", method, f"repos/{repository}/{path}"])
        return json.loads(data) if data.strip() else None

    retry(request, repository, int(os.environ["RUN_ID"]))
