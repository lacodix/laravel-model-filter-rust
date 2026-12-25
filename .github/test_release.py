import base64
import copy
import json
import subprocess
import textwrap
import unittest
from io import StringIO
from pathlib import Path
from unittest.mock import patch

import release


REPO = "lacodix/laravel-model-filter-rust"
NAME = "lacodix-laravel-model-filter"
BASE, HEAD, MERGE = "a" * 40, "b" * 40, "c" * 40
API = f"https://api.github.com/repos/{REPO}"
INDEX = f"https://index.crates.io/la/co/{NAME}"
TIMELINE = API + "/issues/7/timeline?per_page=100"
MERGED = {"event": "merged", "commit_id": MERGE}
PATCH = {"event": "labeled", "label": {"name": "release:patch"}}
REMOVED = dict(PATCH, event="unlabeled")
VETO = {"event": "labeled", "label": {"name": "norelease"}}
UNVETO = dict(VETO, event="unlabeled")
WORKFLOWS = Path(__file__).parent / "workflows"


def files(version):
    return {
        "Cargo.toml": f'[package]\r\nname = "{NAME}"\r\nversion = "{version}" # own\r\n'
                      '[dependencies]\r\nexample = { version = "0.2.0" }\r\n',
        "Cargo.lock": '[[package]]\nname = "example"\nversion = "0.2.0"\n\n'
                      f'[[package]]\nname = "{NAME}"\nversion = "{version}"\n',
    }


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        offline = patch("urllib.request.urlopen", side_effect=AssertionError("network disabled"))
        offline.start()
        self.addCleanup(offline.stop)
        self.pr = {
            "number": 7, "state": "open", "merged_at": None, "merge_commit_sha": None,
            "labels": [{"name": "release:patch"}],
            "base": {"repo": {"full_name": REPO}, "ref": "main", "sha": BASE},
            "head": {"repo": {"full_name": REPO}, "ref": "topic", "sha": HEAD},
        }
        self.event = {"repository": {"full_name": REPO}, "action": "labeled",
                      "number": 7, "pull_request": copy.deepcopy(self.pr)}
        self.push = {"repository": self.event["repository"], "ref": "refs/heads/main",
                     "after": MERGE, "deleted": False, "forced": False}
        self.sources = {BASE: files("0.2.0"), HEAD: files("0.2.0"), MERGE: files("0.2.1")}
        self.head_entry = {}
        self.truncated = False
        self.versions = ["0.1.0", "0.2.0"]
        self.commits = []
        self.collision = False
        self.reads = []
        self.associations = []
        self.timelines = []
        self.refresh = None

    def api(self, url, body=None):
        self.reads.append(url)
        if url == INDEX:
            return "\n".join(json.dumps({"name": NAME, "vers": v, "yanked": v == "0.2.10"})
                             for v in self.versions)
        if url == API + "/pulls/7":
            if self.refresh and self.reads.count(url) > 1:
                return self.refresh
            return self.pr
        if url == API + f"/commits/{MERGE}/pulls?per_page=100":
            return self.associations.pop(0)
        if url == TIMELINE:
            return self.timelines.pop(0)
        for commit, source in self.sources.items():
            tree = commit[0] * 39 + "0"
            if url == API + f"/git/commits/{commit}":
                return {"sha": commit, "tree": {"sha": tree}}
            entries = []
            for i, (path, content) in enumerate(source.items(), 1):
                blob = commit[0] * 39 + str(i)
                entry = {"path": path, "type": "blob", "mode": "100644", "sha": blob}
                if commit == HEAD and path == "Cargo.toml":
                    entry.update(self.head_entry)
                entries.append(entry)
                # The Contents API would dereference the symlink to a valid manifest.
                if url in (API + f"/contents/{path}?ref={commit}", API + f"/git/blobs/{blob}"):
                    return {"sha": blob, "encoding": "base64", "content": base64.b64encode(content.encode()).decode()}
            if url == API + f"/git/trees/{tree}":
                return {"sha": tree, "truncated": self.truncated, "tree": entries}
        if url == "https://api.github.com/graphql":
            self.commits.append(body["variables"]["input"])
            if self.collision:
                return {"errors": [{"message": "head changed"}]}
            return {"data": {"createCommitOnBranch": {"commit": {"oid": "d" * 40}}}}
        self.fail(url)

    def prepare(self):
        release.prepare(self.event, self.api)

    def merged(self, timeline=None):
        self.pr.update(state="closed", merged_at="2026-01-01T00:00:00Z", merge_commit_sha=MERGE)
        self.associations = [[self.pr]]
        if timeline is None:
            timeline = [{"event": "labeled", "label": item} for item in self.pr["labels"]]
            timeline += [MERGED, {"event": "closed"}]
        self.timelines = [timeline]

    def validate(self):
        return release.validate(self.push, MERGE, self.sources[MERGE], self.api, lambda _: None)

    def test_prepare_all_labels_and_exact_bytes(self):
        for label, version in [("patch", "0.2.1"), ("minor", "0.3.0"), ("major", "1.0.0")]:
            with self.subTest(label=label):
                self.pr["labels"] = [{"name": "release:" + label}, {"name": "docs"}]
                self.prepare()
                commit = self.commits.pop()
                self.assertEqual(commit["expectedHeadOid"], HEAD)
                self.assertEqual(commit["branch"], {"repositoryNameWithOwner": REPO, "branchName": "topic"})
                changes = commit["fileChanges"]["additions"]
                self.assertEqual(len(changes), 2)
                self.assertEqual({f["path"]: base64.b64decode(f["contents"]).decode() for f in changes},
                                 files(version))
                self.assertEqual(self.reads[-2], API + "/pulls/7")
                self.assertIn(API + f"/git/commits/{BASE}", self.reads)
                self.assertIn(API + f"/git/commits/{HEAD}", self.reads)
                self.assertIn(API + f"/git/blobs/{BASE[:39]}2", self.reads)

    def test_refuse_nonregular_or_incomplete_tree_before_write(self):
        for entry in [{"mode": "120000"}, {"mode": "160000", "type": "commit"},
                      {"mode": "100755"}, {"sha": "../bad"}, {"path": "other/Cargo.toml"}]:
            with self.subTest(entry=entry):
                self.head_entry = entry
                with self.assertRaises(ValueError):
                    self.prepare()
                self.assertFalse(self.commits)
        self.head_entry = {}
        self.truncated = True
        with self.assertRaises(ValueError):
            self.prepare()
        self.assertFalse(self.commits)

    def test_reprepare_after_unlabel_and_no_duplicate(self):
        self.event["action"] = "unlabeled"
        self.sources[HEAD] = files("0.3.0")
        self.prepare()
        self.sources[HEAD] = files("0.2.1")
        self.prepare()
        self.assertEqual(len(self.commits), 1)

    def test_default_minor_preparation_and_exact_merge(self):
        self.event["action"] = "opened"
        for labels in [[], [{"name": "release:other"}]]:
            with self.subTest(labels=labels):
                self.pr.update(state="open", merged_at=None, labels=labels)
                self.prepare()
                changes = self.commits.pop()["fileChanges"]["additions"]
                self.assertEqual({f["path"]: base64.b64decode(f["contents"]).decode() for f in changes},
                                 files("0.3.0"))
                self.sources[MERGE] = files("0.3.0")
                self.merged()
                self.assertEqual(self.validate(), ("0.3.0", "minor"))
                self.sources[MERGE] = files("0.2.1")
                self.merged()
                with self.assertRaisesRegex(ValueError, "Merged package must be 0.3.0"):
                    self.validate()

    def test_prepare_bump_precedence(self):
        for labels, version in [
            (["minor", "patch"], "0.3.0"),
            (["patch", "major"], "1.0.0"),
            (["major", "patch", "minor"], "1.0.0"),
        ]:
            with self.subTest(labels=labels):
                self.pr["labels"] = [{"name": "release:" + label} for label in labels]
                self.prepare()
                changes = self.commits.pop()["fileChanges"]["additions"]
                self.assertEqual({f["path"]: base64.b64decode(f["contents"]).decode() for f in changes},
                                 files(version))
        self.assertFalse(self.commits)

    def test_norelease_restores_base_and_vetoes_publication(self):
        for overrides in [[], [PATCH["label"]], [PATCH["label"], {"name": "release:major"}]]:
            with self.subTest(overrides=overrides):
                self.pr.update(state="open", merged_at=None, labels=overrides + [VETO["label"]])
                self.sources[BASE] = files("0.2.1")
                self.sources[HEAD] = files("0.3.0")
                self.prepare()
                changes = self.commits.pop()["fileChanges"]["additions"]
                self.assertEqual({f["path"]: base64.b64decode(f["contents"]).decode() for f in changes},
                                 files("0.2.1"))
                self.sources[HEAD] = files("0.2.1")
                self.prepare()
                self.assertFalse(self.commits)
                self.merged()
                self.assertIsNone(self.validate())
                self.assertNotIn(INDEX, self.reads)

    def test_norelease_keeps_recovery_to_latest_published_version(self):
        self.pr["labels"] = [VETO["label"]]
        self.sources[BASE] = files("0.3.0")
        self.sources[HEAD] = files("0.2.0")
        self.prepare()
        self.assertFalse(self.commits)
        self.assertEqual(self.reads.count(INDEX), 1)

    def test_norelease_restores_base_for_other_lower_versions(self):
        self.pr["labels"] = [VETO["label"]]
        self.sources[BASE] = files("0.3.0")
        for version in ["0.1.0", "0.2.1"]:
            with self.subTest(version=version):
                self.sources[HEAD] = files(version)
                self.prepare()
                changes = self.commits.pop()["fileChanges"]["additions"]
                self.assertEqual({f["path"]: base64.b64decode(f["contents"]).decode() for f in changes},
                                 files("0.3.0"))

    def test_pending_base_only_allows_identical_target(self):
        self.pr["labels"] = []
        self.sources[BASE] = files("0.3.0")
        self.sources[HEAD] = files("0.3.0")
        self.prepare()
        self.assertFalse(self.commits)
        self.sources[HEAD] = files("0.2.0")
        self.prepare()
        self.assertEqual(self.commits.pop()["message"]["headline"], f"Prepare {NAME} 0.3.0")
        self.sources[BASE] = files("0.2.1")
        with self.assertRaises(ValueError):
            self.prepare()
        self.pr["labels"] = [PATCH["label"]]
        self.prepare()
        self.assertEqual(self.commits.pop()["message"]["headline"], f"Prepare {NAME} 0.2.1")
        self.pr["labels"] = [{"name": "release:major"}]
        with self.assertRaises(ValueError):
            self.prepare()
        self.assertFalse(self.commits)

    def test_unsafe_preparation(self):
        for key, value in [("number", "7/../8"), ("action", "closed")]:
            with self.subTest(key=key):
                self.event[key] = value
                with self.assertRaises(ValueError):
                    self.prepare()
                self.event[key] = 7 if key == "number" else "labeled"
        for side, field, value in [("head", "repo", None), ("head", "ref", "main"),
                                   ("base", "ref", "dev"), ("head", "sha", MERGE)]:
            self.pr = copy.deepcopy(self.event["pull_request"])
            self.pr[side][field] = value
            with self.assertRaises(ValueError):
                self.prepare()
        self.assertFalse(self.commits)

    def test_stale_refresh_and_cas(self):
        for change in [{"state": "closed"}, {"labels": []}, {"head": dict(self.pr["head"], sha=MERGE)},
                       {"base": dict(self.pr["base"], sha=MERGE)}]:
            self.refresh = dict(self.pr, **change)
            self.reads.clear()
            with self.assertRaises(ValueError):
                self.prepare()
        self.assertFalse(self.commits)
        self.refresh = None
        self.collision = True
        with self.assertRaisesRegex(ValueError, "head changed"):
            self.prepare()
        self.assertEqual(len(self.commits), 1)

    def test_identity_and_lock_mismatch(self):
        for path, content in [("Cargo.toml", files("0.2.0")["Cargo.toml"].replace(NAME, "other")),
                              ("Cargo.lock", files("0.3.0")["Cargo.lock"]),
                              ("Cargo.lock", files("0.2.0")["Cargo.lock"] + "source = 'git+x'\n")]:
            self.sources[HEAD] = dict(files("0.2.0"), **{path: content})
            with self.assertRaises(ValueError):
                self.prepare()
        self.assertFalse(self.commits)

    def test_ambiguous_version_text_fails_closed(self):
        manifest = self.sources[HEAD]["Cargo.toml"]
        self.sources[HEAD]["Cargo.toml"] = manifest.replace(
            " # own", ' # own\n description = """\nversion = "0.2.0"\n"""')
        with self.assertRaises(ValueError):
            self.prepare()
        self.assertFalse(self.commits)

    def test_reprepare_after_new_release(self):
        self.versions.append("0.2.1")
        self.sources[BASE] = files("0.2.1")
        self.sources[HEAD] = files("0.2.1")
        self.event["action"] = "synchronize"
        self.prepare()
        self.assertEqual(self.commits[0]["message"]["headline"], f"Prepare {NAME} 0.2.2")

    def test_numeric_yanked_stable_and_baseline(self):
        self.versions += ["0.2.10", "0.2.9", "2.0.0-rc.1"]
        self.assertEqual(release.next_version("patch", self.api), "0.2.11")
        self.assertEqual(release.next_version("minor", self.api), "0.3.0")
        self.assertEqual(release.next_version("major", self.api), "1.0.0")
        with self.assertRaises(ValueError):
            self.prepare()
        self.versions.remove("0.2.0")
        with self.assertRaisesRegex(ValueError, "0.2.0"):
            release.next_version("patch", self.api)

    def test_bootstrap_exact_merge_and_association_lag(self):
        self.merged()
        self.associations.insert(0, [])
        self.assertEqual(self.validate(), ("0.2.1", "patch"))
        self.assertEqual(self.reads.count(API + f"/commits/{MERGE}/pulls?per_page=100"), 2)
        for path in self.sources[MERGE]:
            self.sources[MERGE] = dict(files("0.2.1"), **{path: files("0.2.0")[path]})
            self.merged()
            with self.assertRaises(ValueError):
                self.validate()

    def test_merge_time_labels_ignore_later_changes(self):
        self.merged([VETO, MERGED, UNVETO])
        self.assertIsNone(self.validate())
        self.merged([PATCH, VETO, MERGED, UNVETO])
        self.assertIsNone(self.validate())
        self.assertNotIn(INDEX, self.reads)
        del self.pr["labels"]
        self.sources[MERGE] = files("0.3.0")
        self.merged([MERGED, {"event": "closed"}, PATCH, VETO])
        self.assertEqual(self.validate(), ("0.3.0", "minor"))
        self.merged([PATCH, REMOVED, VETO, UNVETO, MERGED, PATCH])
        self.assertEqual(self.validate(), ("0.3.0", "minor"))
        self.sources[MERGE] = files("0.2.1")
        self.merged([PATCH, MERGED, REMOVED])
        self.assertEqual(self.validate(), ("0.2.1", "patch"))

    def test_explicit_minor_and_major_at_merge(self):
        for bump, version in [("minor", "0.3.0"), ("major", "1.0.0")]:
            self.pr["labels"] = [{"name": "release:" + bump}]
            self.sources[MERGE] = files(version)
            self.merged()
            self.assertEqual(self.validate(), (version, bump))

    def test_bump_precedence_at_merge(self):
        minor = {"event": "labeled", "label": {"name": "release:minor"}}
        major = {"event": "labeled", "label": {"name": "release:major"}}
        self.sources[MERGE] = files("1.0.0")
        self.merged([major, PATCH, minor, MERGED, dict(major, event="unlabeled")])
        self.assertEqual(self.validate(), ("1.0.0", "major"))
        self.sources[MERGE] = files("0.3.0")
        self.merged([minor, PATCH, MERGED, dict(minor, event="unlabeled")])
        self.assertEqual(self.validate(), ("0.3.0", "minor"))
        self.sources[MERGE] = files("0.2.1")
        self.merged([minor, PATCH, dict(minor, event="unlabeled"), MERGED])
        self.assertEqual(self.validate(), ("0.2.1", "patch"))

    def test_merge_marker_lag_and_incomplete_evidence(self):
        self.merged()
        self.timelines.insert(0, [PATCH])
        self.assertEqual(self.validate(), ("0.2.1", "patch"))
        self.assertEqual(self.reads.count(TIMELINE), 2)
        for events in ([], [{"event": "closed"}], [dict(MERGED, commit_id=HEAD)],
                       [{"event": "labeled"}, MERGED], [PATCH, {"event": "closed"}],
                       [PATCH, dict(MERGED, commit_id=HEAD)],
                       [PATCH, MERGED, MERGED], [PATCH, {"event": "unlabeled"}, MERGED]):
            self.merged(events)
            self.timelines *= 4
            self.reads.clear()
            with self.assertRaises(ValueError):
                self.validate()
            self.assertNotIn(INDEX, self.reads)

    def test_invalid_associated_pr_number(self):
        for number in [True, 0, "7/../8"]:
            self.merged()
            self.pr["number"] = number
            with self.assertRaises(ValueError):
                self.validate()
        self.assertNotIn(TIMELINE, self.reads)

    def test_push_ref_guards(self):
        for change in [{"forced": True}, {"deleted": True}, {"after": HEAD},
                       {"ref": "refs/tags/main"}, {"ref": "refs/heads/topic"},
                       {"repository": {"full_name": "other/repo"}}]:
            with self.subTest(change=change), self.assertRaises(ValueError):
                release.validate(dict(self.push, **change), MERGE, {}, self.api, lambda _: None)
        self.assertFalse(self.reads)

    def test_missing_unmerged_unrelated_fork_and_ambiguity(self):
        for change in [None, {"merged_at": None}, {"merge_commit_sha": HEAD},
                       {"base": dict(self.pr["base"], ref="dev")},
                       {"head": dict(self.pr["head"], repo={"full_name": "other/repo"})}]:
            self.pr = copy.deepcopy(self.event["pull_request"])
            self.merged()
            if change is None:
                self.associations = [[]] * 4
            else:
                self.pr.update(change)
                self.associations *= 4
            self.assertIsNone(self.validate())
        self.merged()
        self.associations[0].append(dict(self.pr, number=8))
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            self.validate()
        self.assertNotIn(INDEX, self.reads)

    def test_publish_recheck_and_explicit_recovery(self):
        for label in ["patch", ""]:
            self.versions = ["0.1.0", "0.2.0"]
            release.guard(self.sources[MERGE], "0.2.1", label, self.api)
            for collision, reason in [("0.2.1", "already published"), ("0.3.0", "superseded")]:
                self.versions = ["0.1.0", "0.2.0", collision]
                with self.assertRaisesRegex(ValueError, "stale" if label else reason):
                    release.guard(self.sources[MERGE], "0.2.1", label, self.api)
        self.versions = ["0.1.0", "0.2.0", "0.2.1"]
        with self.assertRaises(ValueError):
            release.guard(files("0.3.0"), "0.3.0", "patch", self.api)
        release.guard(files("0.3.0"), "0.3.0", "", self.api)
        prerelease = "0.3.0-rc.1"
        release.guard(files(prerelease), prerelease, "", self.api)
        self.versions.append(prerelease)
        with self.assertRaises(ValueError):
            release.guard(files(prerelease), prerelease, "", self.api)

    def test_validate_outputs_for_manual_and_push(self):
        env = {"GITHUB_EVENT_PATH": "event", "GITHUB_OUTPUT": "output", "GITHUB_SHA": MERGE,
               "GITHUB_EVENT_NAME": "workflow_dispatch", "VERSION": "0.2.1"}
        inputs = dict(self.sources[MERGE], event=json.dumps(self.push))
        output = StringIO()
        with (patch.object(release.os, "environ", env), patch.object(release.sys, "argv", ["release.py", "validate"]),
              patch.object(Path, "read_text", lambda path: inputs[str(path)]),
              patch("builtins.open") as opener, patch.object(release, "request", self.api),
              patch.object(release.time, "sleep", lambda _: None)):
            opener.return_value.__enter__.return_value = output
            release.main()
            self.assertEqual(output.getvalue(), f"sha={MERGE}\nversion=0.2.1\nlabel=\n")
            self.assertFalse(self.reads)
            env["VERSION"] = "0.2.0"
            with self.assertRaises(ValueError):
                release.main()
            env["GITHUB_EVENT_NAME"] = "push"
            self.pr["labels"] = [VETO["label"]]
            self.merged()
            with patch("sys.stdout", new_callable=StringIO) as log:
                release.main()
                self.assertIn("norelease", log.getvalue())
            self.assertNotIn(INDEX, self.reads)
            self.assertEqual(output.getvalue(), f"sha={MERGE}\nversion=0.2.1\nlabel=\n")
            self.pr["labels"] = []
            inputs.update(files("0.3.0"))
            self.merged()
            release.main()
            self.assertTrue(output.getvalue().endswith(f"sha={MERGE}\nversion=0.3.0\nlabel=minor\n"))
            inputs.update(files("0.2.1"))
            self.pr["labels"] = [{"name": "release:patch"}]
            self.merged()
            release.main()
            self.assertTrue(output.getvalue().endswith(f"sha={MERGE}\nversion=0.2.1\nlabel=patch\n"))

    def test_actual_package_round_trip(self):
        root = WORKFLOWS.parent.parent
        original = {path: (root / path).read_bytes().decode() for path in release.FILES}
        version = release.package_version(original)
        changed = release.updated(original, "99.0.0")
        self.assertEqual(release.updated(changed, version), original)


class WorkflowTests(unittest.TestCase):
    def test_exact_repository_and_ref_before_checkout(self):
        workflow = (WORKFLOWS / "release.yml").read_text()
        validate = workflow.split("  validate:\n")[1].split("  prepare:\n")[0]
        first = validate.split("    steps:\n")[1].split("\n      - ", 1)[0]
        self.assertIn("run: |\n", first)
        guard = textwrap.dedent(first.split("run: |\n")[1])
        for repo, ref, expected in [(REPO, "refs/heads/main", 0), (REPO, "refs/heads/Main", 1),
                                    (REPO.upper(), "refs/heads/main", 1)]:
            with self.subTest(repo=repo, ref=ref):
                result = subprocess.run(["/usr/bin/bash", "-e", "-c", guard],
                                        env={"GITHUB_REPOSITORY": repo, "GITHUB_REF": ref})
                self.assertEqual(result.returncode, expected)

    def test_bindings(self):
        workflow = (WORKFLOWS / "release.yml").read_text()
        ci = (WORKFLOWS / "ci.yml").read_text()
        self.assertIn("push:\n    branches: [main]", workflow)
        self.assertIn("pull_request_target:", workflow)
        self.assertIn("default: false", workflow)
        _, tail = workflow.split("  validate:\n")
        validate, tail = tail.split("  prepare:\n")
        prepare, checks = tail.split("  checks:\n")
        checks, publish = checks.split("  publish:\n")
        for job in (prepare, publish):
            self.assertIn("steps:\n      - *require-main", job)
        for job in (prepare, validate, publish):
            self.assertIn(f"github.repository == '{REPO}'", job)
            self.assertIn("github.ref == 'refs/heads/main'", job)
            self.assertIn("persist-credentials: false", job)
        self.assertIn("github.event_name == 'pull_request_target'", prepare)
        self.assertIn("github.event.pull_request.head.repo.full_name == github.repository", prepare)
        self.assertIn("contents: write", prepare)
        self.assertEqual(workflow.count("contents: write"), 1)
        self.assertIn("ref: ${{ github.sha }}", prepare)
        self.assertIn("release.py prepare", prepare)
        self.assertNotIn("cargo ", prepare)
        self.assertIn("github.event_name == 'push'", validate)
        self.assertIn("github.event_name == 'workflow_dispatch'", validate)
        self.assertIn("ref: ${{ github.sha }}", validate)
        self.assertIn("release.py validate", validate)
        self.assertIn("sha: ${{ steps.validate.outputs.sha }}", validate)
        self.assertIn("if: needs.validate.outputs.sha != ''", checks)
        self.assertIn("uses: ./.github/workflows/ci.yml", checks)
        for job in (checks, publish):
            self.assertIn("ref: ${{ needs.validate.outputs.sha }}", job)
        self.assertIn("VERSION: ${{ needs.validate.outputs.version }}", publish)
        self.assertIn("BUMP: ${{ needs.validate.outputs.label }}", publish)
        self.assertIn("needs: [validate, checks]", publish)
        self.assertIn("github.event_name == 'workflow_dispatch' && inputs.publish", publish)
        self.assertIn("github.event_name == 'push' && needs.validate.outputs.label", publish)
        self.assertIn("cancel-in-progress: false", publish)
        self.assertIn("environment: crates-io", publish)
        self.assertEqual(workflow.count("id-token: write"), 1)
        self.assertIn("id-token: write", publish)
        self.assertLess(publish.index("release.py guard"), publish.index("crates-io-auth-action@"))
        self.assertLess(publish.index("crates-io-auth-action@"), publish.index("cargo publish"))
        self.assertEqual(ci.count("ref: ${{ inputs.ref || github.sha }}"), 3)
        self.assertIn("python3 -B .github/test_release.py", ci)
        self.assertNotIn("write", ci)


if __name__ == "__main__":
    unittest.main()
