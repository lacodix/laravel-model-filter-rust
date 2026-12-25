"""Release metadata only. Preparation reads PR files as data through the GitHub API."""

import base64
import json
import os
import re
import sys
import time
import tomllib
import urllib.request
from pathlib import Path

REPO = "lacodix/laravel-model-filter-rust"
NAME = "lacodix-laravel-model-filter"
API = f"https://api.github.com/repos/{REPO}"
INDEX = f"https://index.crates.io/la/co/{NAME}"
FILES = ("Cargo.toml", "Cargo.lock")
LABELS = {"release:patch", "release:minor", "release:major", "norelease"}
RETRY_DELAYS = (1, 2, 4, 0)
VERSION = r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def request(url, body=None):
    headers = {"User-Agent": REPO, "Cache-Control": "no-cache"}
    if url != INDEX:
        headers["Authorization"] = "Bearer " + os.environ["GH_TOKEN"]
        headers["Accept"] = "application/vnd.github+json"
    data = json.dumps(body).encode() if body else None
    if data:
        headers["Content-Type"] = "application/json"
    with urllib.request.urlopen(urllib.request.Request(url, data, headers), timeout=30) as response:
        require('rel="next"' not in response.headers.get("Link", ""), "Incomplete GitHub response")
        text = response.read().decode()
    return text if url == INDEX else json.loads(text)


def numeric(version):
    require(re.fullmatch(VERSION, version), "Expected a stable SemVer")
    return tuple(map(int, version.split(".")))


def published(api):
    versions = set()
    for line in api(INDEX).splitlines():
        entry = json.loads(line)
        require(entry["name"] == NAME, "Wrong crate in registry index")
        versions.add(entry["vers"].partition("+")[0])
    return versions


def stable(versions):
    # Yanked releases still reserve their versions.
    return {numeric(version) for version in versions if "-" not in version}


def latest_stable(api):
    versions = stable(published(api))
    require((0, 2, 0) in versions, "Missing published 0.2.0 baseline")
    return max(versions)


def next_version(label, api, base=None):
    major, minor, patch = latest_stable(api)
    if label == "major":
        target = f"{major + 1}.0.0"
    elif label == "minor":
        target = f"{major}.{minor + 1}.0"
    else:
        require(label == "patch", "Unknown release label")
        target = f"{major}.{minor}.{patch + 1}"
    if base is not None:
        require(numeric(base) == (major, minor, patch) or base == target,
                f"Main must match the latest stable release or the planned version {target}")
    return target


def package_version(files):
    package = tomllib.loads(files["Cargo.toml"])["package"]
    require(package["name"] == NAME, "Wrong package name")
    entries = [p for p in tomllib.loads(files["Cargo.lock"])["package"] if p["name"] == NAME]
    require(len(entries) == 1 and "source" not in entries[0], "Expected one local lock entry")
    version = package["version"]
    # Manual dispatch can also check an explicit prerelease. Keep outputs single-line.
    require(re.fullmatch(r"[0-9A-Za-z.+-]+", version), "Invalid package version")
    require(entries[0]["version"] == version, "Cargo.lock version mismatch")
    return version


def updated(files, version):
    old = package_version(files)
    if old == version:
        return files
    result = {}
    for path, text in files.items():
        # Only accept a plain version assignment in the named package table.
        header = "[package]" if path == "Cargo.toml" else "[[package]]"
        sections = re.split(r"(?m)(?=^[ \t]*\[)", text)
        edits = 0
        for i, section in enumerate(sections):
            if section.partition("\n")[0].strip() != header:
                continue
            if not re.search(rf'(?m)^[ \t]*name[ \t]*=[ \t]*"{NAME}"[ \t]*(?:#.*)?\r?$', section):
                continue
            pattern = rf'(?m)^([ \t]*version[ \t]*=[ \t]*"){re.escape(old)}(")'
            sections[i], count = re.subn(pattern, lambda m: m[1] + version + m[2], section)
            edits += count
        require(edits == 1, f"Expected one package version assignment in {path}")
        result[path] = "".join(sections)
    require(package_version(result) == version, "Unsupported package version formatting")
    return result


def sha(value):
    require(re.fullmatch("[0-9a-f]{40}", value), "Invalid commit SHA")
    return value


def read_files(api, commit):
    # The Contents API can dereference symlinks. Check the pinned root tree first.
    revision = api(f"{API}/git/commits/{sha(commit)}")
    require(revision["sha"] == commit, "Commit SHA mismatch")
    tree_id = sha(revision["tree"]["sha"])
    tree = api(f"{API}/git/trees/{tree_id}")
    require(tree["sha"] == tree_id and tree["truncated"] is False, "Incomplete or mismatched Git tree")
    blobs = {}
    for path in FILES:
        entries = [item for item in tree["tree"] if item["path"] == path]
        require(len(entries) == 1 and entries[0]["type"] == "blob" and entries[0]["mode"] == "100644",
                f"Expected a regular file at {path}")
        blobs[path] = sha(entries[0]["sha"])
    files = {}
    for path, blob in blobs.items():
        data = api(f"{API}/git/blobs/{blob}")
        require(data["sha"] == blob, "Blob SHA mismatch")
        require(data["encoding"] == "base64", "Expected base64 file contents")
        files[path] = base64.b64decode(data["content"]).decode()
    return files


def eligible(pr):
    return (pr["base"]["ref"] == "main" and pr["head"]["ref"] != "main"
            and all((pr[side]["repo"] or {}).get("full_name") == REPO for side in ("base", "head")))


def release_label(selected):
    if "norelease" in selected:
        return ""
    for bump in ("major", "minor", "patch"):
        if f"release:{bump}" in selected:
            return bump
    return "minor"


def label(pr):
    return release_label(LABELS.intersection(item["name"] for item in pr["labels"]))


def merge_label(number, commit, api, sleep):
    require(type(number) is int and number > 0, "Invalid PR number")
    url = f"{API}/issues/{number}/timeline?per_page=100"
    for delay in RETRY_DELAYS:
        timeline = api(url)
        merges = [i for i, item in enumerate(timeline) if item["event"] == "merged"]
        require(len(merges) <= 1, "Refusing ambiguous merge events")
        if merges:
            end = merges[0]
            require(timeline[end].get("commit_id") == commit, "Merge event does not match push")
            selected = set()
            for item in timeline[:end]:
                action = item["event"]
                if action not in ("labeled", "unlabeled"):
                    continue
                name = (item.get("label") or {}).get("name")
                require(isinstance(name, str) and name, "Incomplete label event")
                if name in LABELS:
                    if action == "labeled":
                        selected.add(name)
                    else:
                        selected.discard(name)
            return release_label(selected)
        if delay:
            sleep(delay)
    raise ValueError("Missing merge event after retries")


def prepare(event, api):
    number = event["number"]
    require(type(number) is int and number > 0, "Invalid PR number")
    require(event["repository"]["full_name"] == REPO and event["action"] in
            ("opened", "reopened", "synchronize", "labeled", "unlabeled"), "Unexpected preparation event")
    url = f"{API}/pulls/{number}"
    pr = api(url)
    require(pr["number"] == number and eligible(pr) and pr["state"] == "open"
            and not pr["merged_at"], "Expected an open same-repository PR to main")
    head = pr["head"]
    require(head["sha"] == event["pull_request"]["head"]["sha"], "Stale PR event")
    bump = label(pr)
    base = package_version(read_files(api, pr["base"]["sha"]))
    version = next_version(bump, api, base) if bump else base
    files = read_files(api, head["sha"])
    if not bump:
        # A recovery PR can restore the latest published version below a pending base.
        candidate = package_version(files)
        if (re.fullmatch(VERSION, candidate) and re.fullmatch(VERSION, base)
                and numeric(candidate) < numeric(base) and numeric(candidate) == latest_stable(api)):
            return
    changes = updated(files, version)
    if changes == files:
        return
    current = api(url)
    require(current["number"] == number and eligible(current) and current["state"] == "open"
            and not current["merged_at"] and label(current) == bump
            and current["base"]["sha"] == pr["base"]["sha"]
            and current["head"]["sha"] == head["sha"] and current["head"]["ref"] == head["ref"],
            "PR changed during preparation")
    commit = {
        "branch": {"repositoryNameWithOwner": REPO, "branchName": head["ref"]},
        "expectedHeadOid": head["sha"],
        "message": {"headline": f"Prepare {NAME} {version}"},
        "fileChanges": {"additions": [
            {"path": path, "contents": base64.b64encode(text.encode()).decode()}
            for path, text in changes.items()
        ]},
    }
    result = api("https://api.github.com/graphql", {
        "query": """mutation($input: CreateCommitOnBranchInput!) {
            createCommitOnBranch(input: $input) { commit { oid } }
        }""",
        "variables": {"input": commit},
    })
    require(not result.get("errors"), str(result.get("errors")))
    sha(result["data"]["createCommitOnBranch"]["commit"]["oid"])


def validate(event, commit, files, api, sleep):
    require(event["repository"]["full_name"] == REPO and event["ref"] == "refs/heads/main"
            and event["deleted"] is False and event["forced"] is False
            and event["after"] == sha(commit), "Expected a non-forced push to main at the checked commit")
    url = f"{API}/commits/{commit}/pulls?per_page=100"
    for delay in RETRY_DELAYS:
        matches = [pr for pr in api(url) if pr["state"] == "closed" and pr["merged_at"]
                   and pr["merge_commit_sha"] == commit and pr["base"]["ref"] == "main"]
        require(len(matches) <= 1, "Refusing ambiguous merged PRs")
        if matches:
            pr = matches[0]
            if not eligible(pr):
                break
            bump = merge_label(pr["number"], commit, api, sleep)
            if not bump:
                print(f"Skipping publication because PR #{pr['number']} had norelease at merge")
                return None
            version = next_version(bump, api)
            require(package_version(files) == version, f"Merged package must be {version}")
            return version, bump
        if delay:
            sleep(delay)
    print("Skipping publication because no eligible merged PR matched the push SHA")
    return None


def guard(files, version, bump, api):
    require(package_version(files) == version, "Checked package version changed")
    if bump:
        require(version == next_version(bump, api), "Release is stale or already published")
    else:
        versions = published(api)
        candidate = version.partition("+")[0]
        require(candidate not in versions, "Version already published")
        require(numeric(candidate.partition("-")[0]) > max(stable(versions)), "Version superseded")


def main():
    mode = sys.argv[1]
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    if mode == "prepare":
        prepare(event, request)
        return
    files = {path: Path(path).read_text() for path in FILES}
    if mode == "guard":
        guard(files, os.environ["VERSION"], os.environ["BUMP"], request)
        return
    require(mode == "validate", "Unknown release operation")
    commit = sha(os.environ["GITHUB_SHA"])
    if os.environ["GITHUB_EVENT_NAME"] == "workflow_dispatch":
        version, bump = os.environ["VERSION"], ""
        require(package_version(files) == version, "Requested version does not match Cargo.toml")
    else:
        require(os.environ["GITHUB_EVENT_NAME"] == "push", "Unexpected release event")
        release = validate(event, commit, files, request, time.sleep)
        if release is None:
            return
        version, bump = release
    with open(os.environ["GITHUB_OUTPUT"], "a") as output:
        print(f"sha={commit}\nversion={version}\nlabel={bump}", file=output)


if __name__ == "__main__":
    main()
