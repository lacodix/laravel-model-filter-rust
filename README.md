# Laravel Model Filter for Rust

Allowlisted filtering, search, and sorting on existing [Laravel for Rust](https://laravel.com/rust/docs) model queries. This is an independent Rust port of [lacodix/laravel-model-filter](https://github.com/lacodix/laravel-model-filter), not an Eloquent compatibility layer.

This checkout targets Laravel for Rust `0.7.0` and stable Rust `1.99` or later. Filter crate [`0.3.0`](https://crates.io/crates/lacodix-laravel-model-filter/0.3.0) targets Laravel for Rust `0.5.0`; [`0.2.0`](https://crates.io/crates/lacodix-laravel-model-filter/0.2.0) targets `0.4.0`; [`0.1.0`](https://crates.io/crates/lacodix-laravel-model-filter/0.1.0) targets `0.1.5`.

## Install

For an adjacent local checkout:

```toml
[dependencies]
lacodix-laravel-model-filter = { path = "../laravel-model-filter-rust" }
laravel = { package = "laravel-rust", version = "=0.7.0", default-features = false, features = ["database-sqlite"] }
```

Replace `database-sqlite` with `database-postgres` or `database-mysql` for your application. When upgrading an existing application, keep its existing features and update both dependencies together so the app and filter use the same Laravel model and query types. See the [migration notes](docs/migration.md#upgrading-to-laravel-for-rust-070). The core library needs no service provider.

## Quickstart

```rust,no_run
use lacodix_laravel_model_filter::{DEFAULT_GROUP, Direction, Filter, FilterSet, Input, NumericMode, SearchField, SearchMode, Sort};
use laravel::model::model;

#[model]
struct Post {
    id: i64,
    tenant_id: i64,
    title: String,
    score: i64,
    published: bool,
}

async fn list(tenant: i64, query_string: &str) -> laravel::Result<Vec<Post>> {
    let filters = FilterSet::<Post>::new()
        .filter(Filter::boolean("published", Post::published))
        .filter(Filter::numeric("score", Post::score, NumericMode::Between, None, None))
        .searchable(SearchField::new("title", Post::title, SearchMode::Like))
        .sortable(Sort::new("score", Post::score).default_direction(Direction::Desc));
    let bad_request = |error: lacodix_laravel_model_filter::Error| laravel::abort_with(400, error.to_string());
    let input = Input::from_query(query_string).map_err(bad_request)?;
    let visible = Post::query().filter(Post::tenant_id.eq(tenant));
    filters.apply(visible, &input, DEFAULT_GROUP).map_err(bad_request)?.get().await
}
```

Try `published=1&score[]=10&score[]=50&search=rust&sort[score]=asc`. In a Laravel handler, use `Input::from_request(&request)` to read only the URL query. Report malformed input as a client error using your application's error handling. The package never obtains a tenant identifier or privileges from query parameters. It does not replace caller conditions, orderings or pagination. Execute the resulting native query with `.get().await`, `.paginate(...).await`, or another Laravel terminal operation.

For resource definitions, use `prepare` to validate and build a plan without querying the database, and `metadata` to render controls or build a frontend DTO. Prepare request-scoped option catalogs before calling it. Reuse an immutable `FilterSet` across requests only when its options and visibility are the same for those requests.

## More

- [Guide: all filter types, relations, search, sorting, extensions and views](docs/usage.md)
- [Migration from PHP](docs/migration.md) and [feature parity matrix](docs/feature-parity.md)
- [Architecture and framework references](docs/architecture.md)
- [Testing and benchmarks](CONTRIBUTING.md)
- [Changelog](CHANGELOG.md)

MIT. The original PHP package remains independently maintained.
