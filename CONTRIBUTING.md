# Contributing

Use the isolated Rust repository, never a modified PHP checkout. The PHP compatibility baseline and exact framework/skill references are in [architecture](docs/architecture.md). Use the pinned Laravel for Rust APIs rather than inferring them from Eloquent. Before changing behavior, record the PHP reference and add a result-oriented regression test.

```sh
rustup toolchain install 1.99.0 --profile minimal --component rustfmt --component clippy
cargo fmt --all -- --check
cargo check --locked --all-targets --all-features
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo audit
cargo package --locked --all-features --allow-dirty
```

Keep `--all-features` for package verification so the standalone archive exercises the optional integrations and server drivers. Laravel for Rust still needs at least one enabled database driver; the test-only SQLite dependency does not cover standalone library builds. Applications choose their own driver.

SQLite runs in memory. Server driver cases are opt-in and create/drop dedicated fixture tables; only supply **disposable empty databases**, never development or production connections:

```sh
LMF_POSTGRES_URL=postgres://localhost/model_filter_test cargo test --locked --features database-postgres --test drivers postgres -- --ignored --exact
LMF_MYSQL_URL=mysql://localhost/model_filter_test cargo test --locked --features database-mysql --test drivers mysql -- --ignored --exact
LMF_MARIADB_URL=mariadb://localhost/model_filter_test cargo test --locked --features database-mysql --test drivers mariadb -- --ignored --exact
```

Prefer assertions on rows, bindings, ordering, and security boundaries rather than exact SQL formatting. When adding a driver-sensitive feature, verify both the ORM compiler and the actual server. When adding a view, exercise the registered template through a Laravel application.

`bash scripts/test-driver.sh postgres` (or `mysql`, `mariadb`) provisions and destroys an isolated server fixture. Run `bash scripts/test-php-fixture.sh /path/to/isolated-php-reference` against a disposable checkout of the pinned PHP commit with Composer dev dependencies installed to run the shared JSON fixtures on PHP. Do not pass your normal PHP working tree.

See [benchmarks](docs/benchmarks.md) for performance checks. Update the public documentation and parity ledger together with implementation. No GitHub or crates.io publication without maintainer approval and completed release gates.

## Publishing to crates.io

Before enabling releases, protect `main` with required pull requests and CI checks. Restrict merges to authorized maintainers. In Settings → Environments → `crates-io`, set the deployment branch policy to allow only `main` and exclude tags. Verify this setting explicitly. The workflow also checks the repository and ref. Keep the [Trusted Publishing](https://crates.io/docs/trusted-publishing) identity `lacodix/laravel-model-filter-rust`, workflow `release.yml`, environment `crates-io`.

### First automatic release

The correction PR sets both Cargo files and the changelog to `0.3.0` before the updated preparation logic reaches `main`. The latest published version is `0.2.0` and `0.2.1` exists only on `main`. The upgrade from Laravel `0.4.0` to `0.5.0` breaks compatibility with existing consumers of the native model and query types.

Merging this same-repository PR into `main` without a label triggers the incoming workflow to release `0.3.0`. Only merge it unlabeled after review, required checks and explicit release approval from an authorized maintainer. Merge with `norelease` to intentionally skip publication.

### Subsequent releases

Update the changelog for each release. The `norelease` label overrides every bump and skips publication. Otherwise the workflow uses the first label present in this order, `release:major`, `release:minor`, `release:patch`. An unlabeled PR or one with only unrelated labels defaults to a minor bump. Starting from `0.2.0`, `release:patch` gives `0.2.1`, `release:minor` gives `0.3.0`, and `release:major` gives `1.0.0`.

Preparation runs on the trusted base and reads only the two Cargo files from the PR as data. It commits both version changes together to the PR branch when needed. Use a branch in this repository. For an outside contribution, a maintainer can prepare a release on a maintainer branch. Changing labels or updating the head triggers preparation again. Check both versions before merging. If the branch changes during preparation, wait for the new run or reapply the label.

Keep the standard PR checks. After a bot commit, GitHub may require someone with write access to select **Approve workflows to run** in the PR before CI starts. See [GitHub's workflow trigger rules](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow#triggering-a-workflow-from-a-workflow).

Removing the last bump label restores the minor default. Adding `norelease` normally restores the base version in both Cargo files without querying crates.io.

If an unpublished bump reached `main`, open a PR with `norelease` and set both Cargo files to the latest published stable version. For example, restore `0.2.0` if `main` is at `0.3.0` and `0.2.0` is still the latest stable release. Preparation checks the sparse index for this lower stable version and leaves both files untouched on an exact match. Other downgrades revert to the base version. You can also recover an approved release through manual dispatch.

The workflow reads the crates.io sparse index, requires the published `0.2.0` baseline and uses the highest stable version in numeric order, including yanked versions. Preparation requires `main` to match that version or the exact next version planned for the PR. A different pending version blocks preparation. If two PRs race, update the remaining branch from the published release and review the new version and checks before merging. The workflow never changes the version after merge.

The main push must match exactly one merged PR by merge SHA. The workflow replays changes to all four labels before the matching merge event in the PR timeline. Later edits cannot change the release decision, even on a rerun. Direct pushes without that match, tags, forks and unmerged PRs cannot publish. The release runs the full reusable CI on that exact commit alongside normal push CI. Automatic and manual uploads share one publish job at a time. Immediately before requesting a registry token the job checks the index again and refuses stale or already published versions.

### Manual checks and recovery

The workflow tries up to four times each for the PR association and the merge event, waiting 1, 2 and 4 seconds between attempts. A missing association skips publication. A missing, ambiguous or mismatched merge event fails validation. Both GitHub responses must fit on one page of up to 100 entries.

For a missed or failed release, first verify the registry and the reviewed version on `main`. In Actions → **Release to crates.io** → **Run workflow**, choose `main` and enter the exact version from `Cargo.toml`. Leave **Publish to crates.io** unchecked to run version checks and full CI without requesting registry credentials. Check it only for an approved upload. The manual path also refuses a published or superseded version. If the intended release is stale, prepare a new PR against the latest published version.
