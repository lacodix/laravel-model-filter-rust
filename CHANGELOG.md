# Changelog

## Unreleased

- Pin Laravel for Rust to `0.7.0`. Filter declarations are unchanged, but applications must upgrade Laravel and the filter crate together because the public API uses Laravel's native model and query types. See the [migration notes](docs/migration.md#upgrading-to-laravel-for-rust-070).

## 0.3.0

- Default to a minor release on crates.io for approved same-repository PRs merged into `main`. Use `release:patch`, `release:minor` or `release:major` to select the bump. The `norelease` label skips publication even alongside these labels.
- Pin Laravel for Rust to `0.5.0`. Filter definitions are unchanged, but applications must upgrade their Laravel dependency alongside this crate: Laravel `0.4.0` and `0.5.0` model and query types are not interchangeable. See the [migration notes](docs/migration.md#upgrading-to-laravel-for-rust-050).

## 0.2.0

- Upgrade to Laravel for Rust 0.4.0 and verify on stable Rust 1.99.0. Applications must update their `laravel-rust` dependency at the same time because the filter API uses Laravel's native query and model types. See the [framework upgrade guide](https://github.com/laravel/rust-framework/blob/v0.4.0/docs/upgrade.md) for changes to application code, including migration declarations and database types.
- Require `serde_json` 1.0.157 or later to exclude versions affected by RUSTSEC-2026-0649, RUSTSEC-2026-0650, and RUSTSEC-2026-0659.
- See the [0.1 → 0.2 migration notes](docs/migration.md#upgrading-the-rust-package-from-01-to-02) for native ULID, SQLite decimal and JSON-path compatibility changes.

## 0.1.0 — experimental

- Typed filter definitions and request-local preparation on the Laravel for Rust 0.1.5 query builder.
- PHP-style URL parameter shapes for scalar, multi-value, range, named options, search, sorting and pivot timeframes.
- Native relation predicates, named AND/OR groups, custom predicates, and explicit archive visibility.
- Serializable metadata and preset matching; optional embedded MiniJinja controls.
- Optional `make:filter` console scaffold that prints typed declarations.
- See the [parity matrix](docs/feature-parity.md) for compatibility differences and release gates.
