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
