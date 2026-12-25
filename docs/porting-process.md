# Porting process and review record

## Evidence and division of work

- Lead / integration: `gpt-6.2-sol`. The independently maintained PHP repository was not updated or edited. The source/doc/test baseline came from a separate clone at `2332a8a` (v4.11.0); Pest there reported 541 passing tests and 1,326 assertions. The initial Rust port used the published Laravel for Rust 0.1.5 crate and the corresponding framework tag.
- PHP surface analysis and independent test contribution: `gpt-5.6-sol` (a supported substitute for the unavailable 5.2 model). The writer derived six integration tests from PHP source and oracle cases, using an isolated Rust checkout to compile and run them.
- PHP test inventory and Spatie research: `gpt-6.2-sol` in isolated read-only contexts. We used the inventory to map all 45 baseline suite files. This is not a claim that the 541 expanded tests have equivalent Rust tests.
- Independent API design: `gpt-6.2-astra`. It independently recommended the same core split: trusted immutable declarations, prepare from request, append native conditions/orders to an authorized builder. We retained typed relation lifting and explicit archive policy. We chose request-local programmatic catalogs over a context-generic DSL, and inspectable names/metadata instead of preserving mutable populated filters.
- Initial read-only reviews: `gpt-5.6-sol` (feature parity) and `gpt-6.2-astra` (architecture, defensive source review and performance). They operated in different sessions, without reading each other's reports. The initial Rust tree was still receiving docs and tests during these reviews; see re-review status below.

## Findings and disposition

| Review finding | Disposition |
| --- | --- |
| Appending package-owned ORs and sorts could alter existing constraints | Native `Builder::filter` ANDs siblings and groups ORs; both initial reviews agreed application scope and order are retained. SQL/binding and live driver regression cases exist. |
| Native SQLite `Timestamp` storage differs from a civil date binding | `PivotWindow::timestamp` binds the same type; `civil` and `civil_expressions` cover civil columns. Regression stores timestamps with Laravel bindings. |
| Last second dropped subsecond values | Calendar bounds are half-open through the start of the next period. `not_current` retains instant semantics. Fixed historical windows do not read the clock. |
| Finite check on the wrong numeric type and direct aggregate promised in `WHERE` | Only `NumericValue` types (or an application-owned numeric newtype) can use `numeric`; the actual parsed float must be finite. `numeric_expr` accepts scalar subqueries, not aggregates requiring `HAVING`. |
| Named null override could drop a custom search entirely | Named entries are resolved before interpreting their mode; only built-in fields validate override modes. Array null entries are ignored. |
| Named checkbox blank had drifted from PHP false | Only NULL is omitted from named flag values. The shared fixture includes the blank GET value. The renderer omits undecided option values using a disabled placeholder. |
| Positive timeframe blank ID was treated as absent; inverted equals array behavior differs | Blank ID now fails validation; omitted ID remains optional. Deliberate differences: all-blank packaged controls are treated as absent, and a flat inverted list narrows to catalog IDs instead of ignoring them. |
| Legacy case folding and escaped-sensitive patterns differ | PostgreSQL native `Expr::like` really uses `ILIKE` as compiler and live tests show; the parity review's PostgreSQL concern was not a defect. MySQL/MariaDB insensitive search follows collation; SQLite folds ASCII only. Escaped-sensitive patterns remain an explicit pinned ORM limitation. |
| Catalog preparation and lookup were quadratic; search allocated excess terms before checking budget | Indexed catalogs keep render order separately. Search stops before collecting excess terms. Appending repeated `[]` still scans sibling keys; input caps its cost to 1,024 pairs. An index during decode is possible if measurements justify the extra state. |
| A driver test can leave tables on panic | Published runner uses a separately created disposable database per test invocation, and tears it down on script exit even on panic. The ignored direct driver tests require disposable empty databases. |

A read-only Astra re-review on a frozen snapshot confirmed the caller query boundary and surfaced five more correctable behaviors: numeric keys in search/sort lists, boolean inputs to numeric filters, empty scalar choice keys, named flag form resubmission, and the maximum civil timeframe date. Each has a regression that failed before the correction and passed after it. The review also found that SQLite `CURRENT_TIMESTAMP` writes civil text, unlike Laravel's timestamp bindings. Consistent storage is a requirement for `PivotWindow`; mixed representations remain unsupported and are now called out in the API, usage and migration guides.

A focused Astra follow-up found that numeric HTML controls still converted rejected boolean values to numbers on resubmission. Numeric preparation and controls now share scalar shape validation; a rendered-form regression covers invalid scalar and range inputs.

## Reusable practices

Use the official Laravel skeleton skills `writing-laravel-rust-apps`, `database-and-models`, `testing-laravel-rust-apps` and `validation-and-input`. Inspect the actual source for predicate grouping, date binding and relation aliases: application-skeleton tags, source tags, and published crate versions are different artifacts. Minimal compile probes caught trait-import and macro binding errors. Tiny per-driver result tests caught behavior that a SQL-string comparison could not guarantee. Symfony request decoding, collation, exact casts and PHP runtime reflection need separate migration decisions. Fixtures that assert returned IDs and a test-source inventory are both useful; neither replaces the other.

Future ports can automate source-test inventory, bracket-input generation, JSON fixtures, isolated driver provisioning, doctests, and package archive inspection. Keep review candidates frozen and preserve explicit independent results. The reusable `laravel-rust-package-porting` Agent Skill excludes package-specific naming and behavior.

## Release gates

Initial 0.1.0 verification: the default and all-feature Rust suites passed, including the README doctest. The all-feature run reported 28 integration tests; its three ignored server-driver tests ran separately and passed on PostgreSQL, MySQL and MariaDB. Both shared PHP/Rust fixtures passed against the pinned PHP baseline. Formatting, Clippy, rustdoc with warnings denied, and the locked dependency audit passed. Cargo packaging verifies the extracted crate; the views, scaffold, relation and shared listing targets have also been run from the archive. This is historical local evidence, not a hosted CI run or verification of a later release.

- Check remaining deviations and cases in the [parity matrix](feature-parity.md) and [test mapping](test-mapping.md). Remaining full PHP regression parity is not asserted.
- Final Claude Opus 5.5 review is pending per maintainer direction and provider rate limit. Do not mark the gate as passed based on other models.
- Publication requires explicit maintainer approval. An unlabeled same-repository PR merged into `main` triggers the release workflow with a minor bump. Only merge it unlabeled after an authorized maintainer explicitly approves the release. The workflow checks that exact merge on push and also supports explicit manual publication. [Release workflow](../CONTRIBUTING.md#publishing-to-cratesio)

## Laravel for Rust 0.4.0 upgrade

The 0.2.0 candidate uses the published framework crate (tag `v0.4.0`, commit `4271251a0a4839c8698088f9e2f2137289a86450`) and stable Rust 1.99.0. The filter implementation is unchanged. The binding test asserts concrete `db::Value` variants to avoid trait-inference overflow on stable while preserving its type, value and order checks. A build with no database driver still fails in the upstream database crate; CI and docs.rs retain all-feature builds.

Local verification: 26 default and 30 all-feature integration tests, the README doctest, and separate PostgreSQL, MySQL and MariaDB tests passed. The Rust suite reran the shared listing and timeframe fixture checks. Formatting, Clippy, rustdoc, archive verification and a refreshed RustSec audit passed. An isolated copy of the demo used a path dependency on the candidate and the new migration APIs, and passed all four HTTP smoke tests with SQLite. The registry-backed demo was not switched to this unpublished version.

A read-only `gpt-6.3-astra` compatibility review flagged changed native behavior for ULID choice keys, zero scale in SQLite decimal text, and JSON-path nulls. The [migration notes](migration.md#upgrading-the-rust-package-from-01-to-02) and regression cases cover these differences without overriding framework behavior. The final Opus release gate remains open.
