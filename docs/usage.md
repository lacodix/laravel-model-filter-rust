# API guide

See the [quickstart](../README.md#quickstart) for a complete model and query. The [crate documentation](https://docs.rs/lacodix-laravel-model-filter) will be available after publication; build it locally with `cargo doc --no-deps --all-features`.

## Definitions and input

`FilterSet<M>` owns the declarations. `filter` adds a definition to `__default`; `group` or `group_with` replaces a named group. A missing group falls back to `__default` unless `strict_groups(true)` is set. Use `Logic::Any` to OR filters within one group; both that group and the separate search predicate are ANDed with the authorized query. Group names should come from server-side routing/context, not directly from untrusted input. `visible(false)` removes a filter from metadata and execution; `applicable(false)` only prevents execution. Unknown request keys are ignored.

Use `Input::from_query`, `Input::from_request`, or `Input::new` with a `serde_json::Map`. `Validation::Ignore` skips a malformed filter in its entirety; `Validation::Reject` returns `Error::InvalidFilter` with the declared filter name. Parse errors and invalid search/sort shapes are always errors. Search and sorting use only the declared fields. Never pass a request string as a SQL identifier, expression, raw fragment, or relation name.

`prepare` does not execute queries. `Prepared::query_names` and `len` report predicates created from active filters only. `is_empty` tests whether there are any filters, search or ordering. Use `apply` to consume the plan or `apply_ref` to use it more than once. Pivot `current` modes capture the clock at preparation; prepare those again per request.

## Built-in filters

| Constructor | Wire examples and semantics |
| --- | --- |
| `Filter::text` / `text_expr` | `title=Rust`; `Equal`, `Contains`, `StartsWith`, `EndsWith`. Pattern modes use native LIKE and leave wildcard characters active. Use an application-owned expression for JSON paths and joined fields. |
| `Filter::boolean` | `published=0` or `published=1`. PHP truthiness: `0` and `"0"` are false, `"false"` is true. Top-level empty and NULL mean absent. |
| `Filter::options` | `flags[published]=1&flags[featured]=0`. Each configured key maps to a typed boolean column; provided columns are ANDed. Unknown keys and NULL are ignored; a submitted empty value casts to false. |
| `Filter::numeric` / `numeric_expr` | `score=5`; bind the declared numeric type. Optional min/max validate input. |
| `Filter::date` / `date_with` | `created=2026-03-04`; compare only the date part. Use `date_with` to parse a non-ISO wire format. |
| `Filter::select` / `select_expr` | `tag=blue` or `tags[]=blue&tags[]=green`. Supply triples `(wire, label, typed value)`. Configure `Equal`, `Contains` (any selected), or `NotContains`; only explicit choices are valid. A `null_label` enables `__null__` and SQL NULL predicates. Rust enums and belongs-to foreign keys use the same catalog constructor. |
| `Filter::belongs_to_many` | `tags[]=1&tags[]=2` against a native relation. `NotContains` negates relation existence, not the related row's ID comparison. |
| `Filter::timeframe` | `tag[mode]=timeframe&tag[values][]=1&tag[from]=2026-03&tag[to]=2026-04`. Use `PivotWindow::timestamp` for nullable `Timestamp` columns or `PivotWindow::civil` for nullable `DateTime` columns with day/month/year precision. `ever` tests membership; `current` overlaps today's configured period; `timeframe` overlaps the supplied period; `start_in_timeframe` and `end_in_timeframe` require the endpoint to be in the period. `never` and `not_current` negate membership or membership active at the current instant. NULL endpoints are unbounded for overlap. |
| `TrashMode` | `trash=with_trashed` or `trash=only_trashed`. Authorize archive access separately. Apply to a scoped builder before ordinary filters. It never removes an existing constraint. |

Date/numeric comparisons use `Equal`, `NotEqual`, `Greater`, `AtLeast`, `Less`, `AtMost`, `Between`, `BetweenExclusive`, `Outside`, `OutsideInclusive`. Ranges use `filter[]=lower&filter[]=upper`. One endpoint can be empty, no bounds means no predicate, and reversed endpoints are not reordered. `Outside` uses `< lower OR > upper`, whereas `OutsideInclusive` includes the endpoints. `NotEqual` is a Rust addition; the PHP numeric/date `NOT_EQUAL` fell back to equality.

For `SelectMode::Equal`, the empty wire key means no selection. To filter for an empty database string, register a nonempty key such as `empty` and bind that key to the empty string.

SQLite compares pivot dates as text. Use `PivotWindow::timestamp` only if all rows in the pivot columns use Laravel's native UTC timestamp encoding. SQLite's `CURRENT_TIMESTAMP` default, including Laravel's `use_current()`, writes a space-separated civil value. Use `PivotWindow::civil` with consistently stored UTC civil datetimes, or normalize existing mixed-format values and their write paths before enabling timeframe filters. The package does not cast mixed SQLite representations or change your schema.

Selections use exact wire values, including leading spaces, commas and quotes; encode them normally in the URL. Load allowed options from an already authorized Laravel query, then map its results to filter triples (for enums use an explicit Rust list or iterator). A belongs-to ID filter applies directly to the base foreign key. Use a relation filter when filtering the related record rather than a foreign key. For distinct-value prepopulation, run a native `distinct`/`pluck` query behind your normal visibility constraints and pass the result as a catalog; no hidden queries are issued by the crate.

## Relations, search and sorting

Lift an inner filter or search field through a `Link::<Parent, _>::new(Parent::relation)` with `.related(...)`. Repeat for deeper paths. Register its external name (e.g. `notes.author.name`) explicitly. For a relation scope, implement `RelationLink` or a custom predicate that ANDs the trusted visibility condition inside `exists_where`. For raw or self-referential paths that require aliases, check the framework's generated SQL for your query shape before exposing the filter.

Search modes: `Equal`, `Like`, `StartsWith`, `EndsWith`, `ContainsAny`, `ContainsAll`, and case-sensitive versions of the five pattern modes. Term modes split whitespace and combine terms within each field, so two related rows with only one term each cannot satisfy `ContainsAll`. Different searchable fields are ORed. `search_for=title`, `search_for[]=title`, and `search_for[title]=starts_with_case` narrow declared names and can override built-in modes. Custom strategy implementations cannot be replaced by an override. Unknown override mode falls back to `Like`. See [migration](migration.md) for collation and literal caveats.

Use `Config` to rename `search`, `search_for`, and `sort`, enable `literal_search`, set `skip_zero_search`, and optionally limit characters and terms. `SearchLimitBehavior::NoResults` is the default exceeded-limit policy; `Reject` returns an error. For PHP-style literal zero search, enable literal matching **and** set `skip_zero_search: false`.

`Sort::new`, `Sort::expression`, and `Sort::custom` register sorts. Declare them in order of precedence. `sort[score]=desc` and `sort[]=score` apply the field; explicit nonempty sort input suppresses defaults even if all entries are unrecognized. Preexisting query ordering remains earlier in precedence. Pass a dynamic direction only through `Direction`, not through string interpolation.

## Extension and metadata

Use `Filter::custom` for application validation and return `Ok(Some(condition))`, `Ok(None)`, or `Err(InvalidValue)`. For example, decode an allowlisted status token and use `Post::published.eq(true) & Post::score.ge(10)` for one composite branch. `SearchField::custom` receives `SearchText` with normalized text, terms and the literal flag. Developer callbacks must bind values and must not perform blocking I/O. Use asynchronous request-local setup before constructing a catalog. Authorization is enforced by the caller's base builder and any explicit relation predicates, not by whether a control is rendered.

`FilterMeta`, `OptionMeta`, and `Preset` serialize independently from predicates. `meta`, `option_meta`, and `presets` attach application-owned presentation data; `preset_state` matches submitted values against presets. Put ordinary filter values, not the preset identifier, in URLs.

## Views

Enable the `views` feature. Register `views::FilterViews` in `Application::configure().with_providers(|providers| { providers.add(FilterViews); })`. Render `views::controls(set.metadata(DEFAULT_GROUP)?, &input, None)` inside a GET form, or pass `Some("listing-form")` to associate controls with that form elsewhere. The bundled `lacodix-filter::controls` is escaped MiniJinja markup; override it in `resources/views/vendor/lacodix-filter/controls.html`. The caller owns the form action, submit controls, CSS, localization, and any preset interactions or query parameter preservation.

## Scaffolding

Enable `scaffold` and register `scaffold::FilterScaffolding` alongside your application's providers. Run `laravel make:filter numeric` or `laravel make:filter timeframe`; the command prints a Rust declaration using illustrative model names. It never writes files or inspects your models. Run `laravel make:filter --help` for the argument and adapt the example to your columns and allowed choices.
