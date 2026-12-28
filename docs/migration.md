# Migrating from the PHP package

Use the existing PHP package as the behavioral oracle; this is not a mechanical migration of the developer API. Nothing in either package requires changes to the other.

| PHP | Rust |
| --- | --- |
| `HasFilters`, `IsSearchable`, `IsSortable` | Explicit `FilterSet<Model>`; compose on an existing `Builder<Model>`. |
| `filterByQueryString`, `searchByQueryString`, `sortByQueryString` | `Input::from_request`; one `.apply(base, &input, group)` call. Register only the capabilities needed for the action. |
| `FilterPreparation`, `PreparedFilters` | `prepare`, followed by `query_names`, `len`, `apply` or `apply_ref`. No mutable filter instances. |
| Eloquent global scopes and SoftDeletes | Apply trusted tenant/visibility constraints explicitly; use `TrashMode` before filtering. The pinned Rust ORM has no equivalent built-in model soft-delete scope to remove. |
| `BelongsToFilter`, `Prepopulation`, `EnumFilter` | Build an explicit typed choice catalog from authorized async queries or Rust enum mappings. Rendering and filtering use this same snapshot. |
| `runsOnRelation`, dotted relation search | Use typed `.related(Link::new(...))` or native `Relation::exists_where`. Register the legacy search key explicitly. |
| `rules`, `mapFilter`, `SearchStrategy` | Type-directed `Filter` factories and model-owned `Filter::custom` / `SearchField::custom` closures. Use `Validation::Reject` to fail a request. |
| Blade controls | Optional MiniJinja controls or app-owned UI built from serializable metadata. Preset state exists; Blade JavaScript, localized labels, and Artisan stubs do not migrate automatically. |

## Check the external contract

- Retain the PHP keys (`search`, `search_for`, `sort`, declared filter names) and common bracket syntax. Rust rejects duplicate scalar paths, scalar/container collisions, invalid UTF-8/percent escapes and oversized requests instead of mimicking PHP's overwrite/truncation rules. Rust preserves literal root dots and spaces rather than PHP's root-name rewriting. Depending on your upstream request normalization, PHP can additionally trim values or turn empty strings into NULL. Rust only normalizes where documented.
- Register the intended input types. An integer filter does not accept a decimal or exponent representation simply because PHP calls it numeric; avoid accidental precision loss. Date ranges use ISO civil dates by default. Timeframe bounds use UTC civil values and framework clock; validate the migration for apps that used another PHP timezone.
- Check existing SQLite pivot storage before switching to `PivotWindow::timestamp`: Laravel Rust's timestamp bindings and SQLite `CURRENT_TIMESTAMP` defaults use different encodings. Keep a single representation in both existing rows and all write paths, and choose the matching `PivotWindow` constructor. See the [usage guide](usage.md).
- Missing filter input is a no-op instead of instantiating or running an unpopulated, mutable PHP filter. PHP validation exception classes/paths and direct `populate()->apply()` bypasses are not reproduced.
- SQL LIKE follows native Laravel for Rust behavior. SQLite case-insensitive behavior is ASCII, not the PHP package's extra Unicode folding; SQLite sensitive LIKE translates SQL wildcards to a GLOB pattern, instead of treating SQLite's native glob syntax as wildcards. PostgreSQL uses native text cast and `ILIKE`. MySQL/MariaDB insensitive matching uses the column collation. Exact equality follows each database's collation. Case-sensitive literal patterns containing `%`, `_`, or backslash return an error until the pinned ORM exposes a portable escaped-sensitive operation; ordinary sensitive and insensitive literal searches are available.
- Preserve the original security boundaries before filtering. Clients do not choose the base query, visibility or sort definitions. Build allowed choices against the same tenant and visibility policy as the listing. Explicitly document where IDs, relation table aliases and scope constraints come from.

See the [feature parity matrix](feature-parity.md) for evidence and outstanding differences. Do not treat the Rust package as a drop-in replacement for an existing PHP listing without checking its actual tests and query strings.

## Upgrading the Rust package from 0.1 to 0.2

Upgrade the application to Laravel for Rust `0.4.0` alongside the filter crate. Follow the [framework upgrade guide](https://github.com/laravel/rust-framework/blob/v0.4.0/docs/upgrade.md) for migration declarations, database types and stored ULIDs. Filter definitions use the same package API, but native bindings and comparisons follow the new framework:

- **ULID choices:** Laravel formats and binds ULIDs in lowercase. Filter choice keys are application-defined and matched exactly. If you derive them from `id.to_string()`, update saved URLs and presets or preserve the previous wire keys explicitly while binding values with the new ULID type. Consider `Validation::Reject` so stale choices return an error rather than silently dropping the filter.
- **Decimals stored as SQLite text:** Laravel now preserves the scale of zero when binding `Decimal`. An equality filter for `0.00` no longer matches an existing TEXT value of `0`. If you want one spelling to match consistently, align stored values, writes and filter input to the same representation.
- **JSON paths:** MySQL and MariaDB extraction and PostgreSQL JSONB comparisons now treat JSON `null` as SQL `NULL`. It is not the string `"null"`. Recheck JSON-path filters that relied on the old behavior, especially inequalities and exclusion filters. Add explicit NULL handling in the application's predicate if those rows should match.

## Upgrading to Laravel for Rust 0.5.0

Upgrade `laravel-rust` in the application to `=0.5.0` at the same time as the filter crate, keeping your existing database driver features. A model or query builder compiled against Laravel `0.4.0` cannot be passed to a filter compiled against `0.5.0`, even though the filter declarations haven't changed. If the application must stay on `0.4.0`, pin the filter to `=0.2.0`.

Follow the [framework upgrade guide](https://github.com/laravel/rust-framework/blob/v0.5.0/docs/upgrade.md#v0-5-0) for application changes. Laravel now retries a query once after a lost connection, including writes, but does not retry cursors or queries inside transactions. This behavior belongs to the framework; the filter crate only composes the query. Review writes that must not run twice before upgrading.

## Upgrading to Laravel for Rust 0.7.0

Upgrade `laravel-rust` in the application to `=0.7.0` alongside the filter crate, keeping your existing features. The filter API uses Laravel's native model and query types, so a builder compiled against `0.5.0` or `0.6.0` cannot be passed to the new filter crate. If the application must stay on `0.5.0`, pin the filter to `=0.3.0`.

From Laravel `0.5.0`, apply the framework's [0.6.0](https://github.com/laravel/rust-framework/blob/v0.7.0/docs/upgrade.md#v0-6-0) and [0.7.0](https://github.com/laravel/rust-framework/blob/v0.7.0/docs/upgrade.md#v0-7-0) instructions in that order. In particular, check models and relations against the existing schema: Laravel `0.6.0` changed some inferred table names (for example, `Feedback` now infers `feedback`, not `feedbacks`). Use an explicit `#[model(table = "feedbacks")]` if your application needs to keep the old table. Applications using Vite should also review `ASSET_URL`, which Laravel `0.7.0` now honors. This filter crate requires no schema or application configuration changes of its own.
