//! Behavioral compatibility fixtures derived from the PHP package's tests and docs.
//!
//! Intentional differences from the PHP suite:
//! - Faker-generated values inside each numeric/date band are replaced by one fixed representative,
//!   while preserving the PHP suite's 39 records and all of its expected counts.
//! - `Carbon::now()` is fixed at 2024-03-01, so the date tests cannot drift with the clock.
//! - The Rust field is named `kind` because `type` is a keyword, but it maps to the same `type`
//!   database column used by the PHP select tests.
//! - PHP's `Rule::in` regression is exercised through Rust's exact wire-value catalog; validation
//!   implementation details differ, but comma, quote, and leading-space values remain literal.

use lacodix_laravel_model_filter::{
    DEFAULT_GROUP, Direction, Error as FilterError, Filter, FilterSet, Input, NumericMode,
    SearchField, SearchMode, SelectMode, Sort, Validation,
};
use laravel::{
    Application,
    config::{Env, database::ConnectionConfig},
    db,
    model::model,
    time::Timestamp,
};

const TABLE: &str = "compatibility_posts";

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[model(table = "compatibility_posts")]
struct Post {
    id: i64,
    title: String,
    content: String,
    counter: i64,
    #[column("type")]
    kind: Option<String>,
    published: bool,
    created_at: Timestamp,
}

#[derive(Clone, Copy)]
struct Fixture {
    id: i64,
    title: &'static str,
    content: &'static str,
    counter: i64,
    kind: Option<&'static str>,
    published: bool,
    created_at: &'static str,
}

impl Fixture {
    fn band(id: i64, counter: i64, created_at: &'static str) -> Self {
        Self {
            id,
            title: "fixture",
            content: "",
            counter,
            kind: None,
            published: false,
            created_at,
        }
    }

    fn text(id: i64, title: &'static str, content: &'static str) -> Self {
        Self {
            id,
            title,
            content,
            counter: 0,
            kind: None,
            published: false,
            created_at: "2024-03-01 12:00:00",
        }
    }
}

fn app() -> Application {
    Application::configure()
        .replace_env(Env::default())
        .with_config(|config, _| {
            let mut connection = ConnectionConfig::new("sqlite::memory:");
            connection.max_connections = 1;
            config.database.default = "compatibility".into();
            config.database.add_connection("compatibility", connection);
        })
        .create()
}

async fn create_table() -> laravel::Result<()> {
    db::query!(
        "CREATE TABLE compatibility_posts (
            id INTEGER PRIMARY KEY,
            title TEXT NOT NULL,
            content TEXT NOT NULL,
            counter INTEGER NOT NULL,
            type TEXT NULL,
            published BOOLEAN NOT NULL,
            created_at TEXT NOT NULL
        )"
    )
    .statement()
    .await?;

    Ok(())
}

async fn insert(rows: impl IntoIterator<Item = Fixture>) -> laravel::Result<()> {
    let rows: Vec<_> = rows
        .into_iter()
        .map(|row| {
            db::values! {
                id: row.id,
                title: row.title,
                content: row.content,
                counter: row.counter,
                "type": row.kind,
                published: row.published,
                created_at: row.created_at,
            }
        })
        .collect();

    db::table(TABLE).insert(rows).await?;
    Ok(())
}

async fn filtered_count(set: &FilterSet<Post>, query: &str, group: &str) -> TestResult<u64> {
    let input = Input::from_query(query)?;
    Ok(set
        .prepare(&input, group)?
        .apply(Post::query())
        .count()
        .await?)
}

async fn filtered_ids(set: &FilterSet<Post>, query: &str) -> TestResult<Vec<i64>> {
    let input = Input::from_query(query)?;
    Ok(set
        .prepare(&input, DEFAULT_GROUP)?
        .apply(Post::query())
        .order_by(Post::id)
        .pluck(Post::id)
        .await?)
}

async fn first_title(set: &FilterSet<Post>, query: &str) -> TestResult<String> {
    let input = Input::from_query(query)?;
    Ok(set
        .prepare(&input, DEFAULT_GROUP)?
        .apply(Post::query())
        .value(Post::title)
        .await?
        .expect("the compatibility fixture is not empty"))
}

fn numeric_and_date_fixtures() -> Vec<Fixture> {
    let mut rows = Vec::new();
    let mut add_band = |count, counter, date| {
        for _ in 0..count {
            rows.push(Fixture::band(rows.len() as i64 + 1, counter, date));
        }
    };

    add_band(15, 1_000, "2024-01-15 12:00:00");
    add_band(7, 7_000, "2024-02-27 12:00:00");
    add_band(4, 12_000, "2024-03-04 12:00:00");
    add_band(10, 17_000, "2024-04-01 12:00:00");
    rows.push(Fixture::band(37, 5_500, "2024-03-08 12:00:00"));
    rows.push(Fixture::band(38, 10_000, "2024-03-01 12:00:00"));
    rows.push(Fixture::band(39, 14_500, "2024-02-23 12:00:00"));
    rows
}

#[tokio::test]
async fn numeric_and_date_modes_preserve_the_php_band_counts() -> TestResult {
    let app = app();

    app.scope(async || {
        create_table().await?;
        insert(numeric_and_date_fixtures()).await?;

        let set = FilterSet::new()
            .filter(Filter::numeric(
                "number_equal",
                Post::counter,
                NumericMode::Equal,
                None,
                None,
            ))
            .filter(Filter::numeric(
                "number_not_equal",
                Post::counter,
                NumericMode::NotEqual,
                None,
                None,
            ))
            .filter(Filter::numeric(
                "number_greater",
                Post::counter,
                NumericMode::Greater,
                None,
                None,
            ))
            .filter(Filter::numeric(
                "number_at_least",
                Post::counter,
                NumericMode::AtLeast,
                None,
                None,
            ))
            .filter(Filter::numeric(
                "number_less",
                Post::counter,
                NumericMode::Less,
                None,
                None,
            ))
            .filter(Filter::numeric(
                "number_at_most",
                Post::counter,
                NumericMode::AtMost,
                None,
                None,
            ))
            .filter(Filter::numeric(
                "number_between",
                Post::counter,
                NumericMode::Between,
                None,
                None,
            ))
            .filter(Filter::numeric(
                "number_between_exclusive",
                Post::counter,
                NumericMode::BetweenExclusive,
                None,
                None,
            ))
            .filter(Filter::numeric(
                "number_outside",
                Post::counter,
                NumericMode::Outside,
                None,
                None,
            ))
            .filter(Filter::numeric(
                "number_outside_inclusive",
                Post::counter,
                NumericMode::OutsideInclusive,
                None,
                None,
            ))
            .filter(Filter::date(
                "date_equal",
                Post::created_at.expr(),
                NumericMode::Equal,
            ))
            .filter(Filter::date(
                "date_not_equal",
                Post::created_at.expr(),
                NumericMode::NotEqual,
            ))
            .filter(Filter::date(
                "date_greater",
                Post::created_at.expr(),
                NumericMode::Greater,
            ))
            .filter(Filter::date(
                "date_at_least",
                Post::created_at.expr(),
                NumericMode::AtLeast,
            ))
            .filter(Filter::date(
                "date_less",
                Post::created_at.expr(),
                NumericMode::Less,
            ))
            .filter(Filter::date(
                "date_at_most",
                Post::created_at.expr(),
                NumericMode::AtMost,
            ))
            .filter(Filter::date(
                "date_between",
                Post::created_at.expr(),
                NumericMode::Between,
            ))
            .filter(Filter::date(
                "date_between_exclusive",
                Post::created_at.expr(),
                NumericMode::BetweenExclusive,
            ))
            .filter(Filter::date(
                "date_outside",
                Post::created_at.expr(),
                NumericMode::Outside,
            ))
            .filter(Filter::date(
                "date_outside_inclusive",
                Post::created_at.expr(),
                NumericMode::OutsideInclusive,
            ));

        let numeric_cases = [
            ("number_equal=10000", 1),
            ("number_not_equal=10000", 38),
            ("number_greater=15000", 10),
            ("number_at_least=14500", 11),
            ("number_less=5000", 15),
            ("number_at_most=5500", 16),
            ("number_between[]=5500&number_between[]=14500", 14),
            (
                "number_between_exclusive[]=5500&number_between_exclusive[]=14500",
                12,
            ),
            ("number_outside[]=5500&number_outside[]=14500", 25),
            (
                "number_outside_inclusive[]=5500&number_outside_inclusive[]=14500",
                27,
            ),
        ];
        for (query, expected) in numeric_cases {
            assert_eq!(
                filtered_count(&set, query, DEFAULT_GROUP).await?,
                expected,
                "{query}"
            );
        }

        let date_cases = [
            ("date_equal=2024-03-01", 1),
            ("date_not_equal=2024-03-01", 38),
            ("date_greater=2024-03-15", 10),
            ("date_at_least=2024-03-08", 11),
            ("date_less=2024-02-16", 15),
            ("date_at_most=2024-02-23", 16),
            ("date_between[]=2024-02-23&date_between[]=2024-03-08", 14),
            (
                "date_between_exclusive[]=2024-02-23&date_between_exclusive[]=2024-03-08",
                12,
            ),
            ("date_outside[]=2024-02-23&date_outside[]=2024-03-08", 25),
            (
                "date_outside_inclusive[]=2024-02-23&date_outside_inclusive[]=2024-03-08",
                27,
            ),
        ];
        for (query, expected) in date_cases {
            assert_eq!(
                filtered_count(&set, query, DEFAULT_GROUP).await?,
                expected,
                "{query}"
            );
        }

        Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
    })
    .await
}

fn select_choices() -> [(String, String, &'static str); 2] {
    [
        ("page".into(), "Page".into(), "page"),
        ("post".into(), "Post".into(), "post"),
    ]
}

#[tokio::test]
async fn nullable_and_unknown_select_options_match_php_behavior() -> TestResult {
    let app = app();

    app.scope(async || {
        create_table().await?;
        let rows = (1..=30).map(|id| {
            let kind = match id {
                1..=15 => Some("page"),
                16..=25 => Some("post"),
                _ => None,
            };
            Fixture {
                kind,
                ..Fixture::band(id, 0, "2024-03-01 12:00:00")
            }
        });
        insert(rows).await?;

        let set = FilterSet::new()
            .filter(Filter::select(
                "type_nullable",
                Post::kind,
                SelectMode::Equal,
                select_choices(),
                Some("None"),
            ))
            .filter(Filter::select(
                "type_nullable_multi",
                Post::kind,
                SelectMode::Contains,
                select_choices(),
                Some("None"),
            ))
            .filter(Filter::select(
                "type_nullable_not_contains",
                Post::kind,
                SelectMode::NotContains,
                select_choices(),
                Some("None"),
            ))
            .filter(Filter::select(
                "type_filter",
                Post::kind,
                SelectMode::Equal,
                select_choices(),
                None,
            ))
            .filter(
                Filter::select(
                    "type_filter_throws",
                    Post::kind,
                    SelectMode::Equal,
                    select_choices(),
                    None,
                )
                .validation(Validation::Reject),
            );

        let cases = [
            ("type_nullable=__null__", 5),
            ("type_nullable=page", 15),
            ("type_nullable=post", 10),
            ("type_nullable_multi[]=__null__", 5),
            (
                "type_nullable_multi[]=page&type_nullable_multi[]=__null__",
                20,
            ),
            ("type_nullable_not_contains[]=__null__", 25),
            (
                "type_nullable_not_contains[]=page&type_nullable_not_contains[]=__null__",
                10,
            ),
            // PHP FILTER validation mode skips an unknown option and leaves all 30 rows.
            ("type_filter=__null__", 30),
            ("type_filter=unknown", 30),
        ];
        for (query, expected) in cases {
            assert_eq!(
                filtered_count(&set, query, DEFAULT_GROUP).await?,
                expected,
                "{query}"
            );
        }

        let error = set
            .prepare(
                &Input::from_query("type_filter_throws=unknown")?,
                DEFAULT_GROUP,
            )
            .unwrap_err();
        assert_eq!(
            error,
            FilterError::InvalidFilter {
                filter: "type_filter_throws".into()
            }
        );

        Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
    })
    .await
}

#[tokio::test]
async fn delimited_select_options_are_exact_literals() -> TestResult {
    let app = app();

    app.scope(async || {
        create_table().await?;
        insert([
            Fixture {
                kind: Some("a,b"),
                ..Fixture::band(1, 0, "2024-03-01 12:00:00")
            },
            Fixture {
                kind: Some("a,b"),
                ..Fixture::band(2, 0, "2024-03-01 12:00:00")
            },
            Fixture {
                kind: Some("\"quoted"),
                ..Fixture::band(3, 0, "2024-03-01 12:00:00")
            },
            Fixture {
                kind: Some(" lead"),
                ..Fixture::band(4, 0, "2024-03-01 12:00:00")
            },
            Fixture {
                kind: Some("plain"),
                ..Fixture::band(5, 0, "2024-03-01 12:00:00")
            },
            Fixture {
                kind: Some("plain"),
                ..Fixture::band(6, 0, "2024-03-01 12:00:00")
            },
            Fixture {
                kind: Some("plain"),
                ..Fixture::band(7, 0, "2024-03-01 12:00:00")
            },
        ])
        .await?;

        let choices = || {
            [
                ("a,b".into(), "Comma".into(), "a,b"),
                ("\"quoted".into(), "Leading quote".into(), "\"quoted"),
                (" lead".into(), "Leading space".into(), " lead"),
                ("plain".into(), "Plain".into(), "plain"),
            ]
        };
        let set = FilterSet::new()
            .filter(Filter::select(
                "awkward",
                Post::kind,
                SelectMode::Equal,
                choices(),
                None,
            ))
            .filter(Filter::select(
                "awkward_multi",
                Post::kind,
                SelectMode::Contains,
                choices(),
                None,
            ));

        assert_eq!(filtered_ids(&set, "awkward=a%2Cb").await?, [1, 2]);
        assert_eq!(filtered_ids(&set, "awkward=%22quoted").await?, [3]);
        assert_eq!(filtered_ids(&set, "awkward=+lead").await?, [4]);
        assert_eq!(filtered_ids(&set, "awkward=plain").await?, [5, 6, 7]);
        assert_eq!(
            filtered_ids(&set, "awkward_multi[]=a%2Cb&awkward_multi[]=%22quoted").await?,
            [1, 2, 3]
        );
        // `a` is not silently treated as the first half of the comma-delimited option.
        assert_eq!(filtered_count(&set, "awkward=a", DEFAULT_GROUP).await?, 7);

        Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
    })
    .await
}

fn search_fixtures() -> [Fixture; 12] {
    [
        Fixture::text(1, "no alpha beta gamma delta test", ""),
        Fixture::text(2, "no alpha beta test gamma delta no", ""),
        Fixture::text(3, "not to be found", "also not to be found"),
        Fixture::text(4, "test alpha beta gamma delta no", ""),
        Fixture::text(5, "", "START alpha beta gamma delta no"),
        Fixture::text(6, "test", ""),
        Fixture::text(7, "", "no alpha beta gamma delta test"),
        Fixture::text(8, "", "no alpha beta gamma delta THEEND"),
        Fixture::text(9, "", "no alpha beta test fake foobar gamma delta no"),
        Fixture::text(10, "", "no alpha beta TEST fake FOOBAR gamma delta no"),
        Fixture::text(11, "", "test alpha beta gamma delta no"),
        Fixture::text(12, "", "test"),
    ]
}

#[tokio::test]
async fn search_field_and_mode_overrides_match_php_counts() -> TestResult {
    let app = app();

    app.scope(async || {
        create_table().await?;
        insert(search_fixtures()).await?;

        let set = FilterSet::new()
            .searchable(SearchField::new("title", Post::title, SearchMode::Like))
            .searchable(SearchField::new("content", Post::content, SearchMode::Like));

        let cases = [
            ("search=test", 9),
            ("search=test&search_for=title", 4),
            ("search=test&search_for[]=title&search_for[]=content", 9),
            (
                "search=test&search_for[title]=equal&search_for[content]=like",
                6,
            ),
            (
                "search=test&search_for[title]=equal&search_for[content]=equal",
                2,
            ),
            (
                "search=test&search_for[title]=starts_with&search_for[content]=ends_with",
                4,
            ),
            // PHP ignores an unknown restricted field, leaving the original 12-row query intact.
            ("search=page&search_for[type]=equal", 12),
        ];
        for (query, expected) in cases {
            assert_eq!(
                filtered_count(&set, query, DEFAULT_GROUP).await?,
                expected,
                "{query}"
            );
        }

        Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
    })
    .await
}

fn group_fixtures() -> Vec<Fixture> {
    let mut rows = Vec::new();
    for (count, published, counter) in [
        (7, false, 1_000),
        (5, true, 1_000),
        (7, false, 7_000),
        (5, true, 7_000),
        (7, false, 15_000),
        (5, true, 15_000),
    ] {
        for _ in 0..count {
            let id = rows.len() as i64 + 1;
            rows.push(Fixture {
                published,
                ..Fixture::band(id, counter, "2024-03-01 12:00:00")
            });
        }
    }
    rows
}

#[tokio::test]
async fn groups_expose_and_apply_only_their_visible_filters() -> TestResult {
    let app = app();

    app.scope(async || {
        create_table().await?;
        insert(group_fixtures()).await?;

        let set = FilterSet::new()
            .group(
                "frontend",
                [
                    Filter::options("published_filter", [("published".into(), Post::published)]),
                    Filter::numeric(
                        "hidden_counter",
                        Post::counter,
                        NumericMode::AtMost,
                        None,
                        None,
                    )
                    .visible(false),
                ],
            )
            .group(
                "backend",
                [Filter::numeric(
                    "counter_filter",
                    Post::counter,
                    NumericMode::AtMost,
                    None,
                    None,
                )],
            );

        let frontend: Vec<_> = set
            .metadata("frontend")?
            .map(|meta| meta.name.as_str())
            .collect();
        let backend: Vec<_> = set
            .metadata("backend")?
            .map(|meta| meta.name.as_str())
            .collect();
        assert_eq!(frontend, ["published_filter"]);
        assert_eq!(backend, ["counter_filter"]);

        assert_eq!(
            filtered_count(&set, "published_filter[published]=1", "frontend").await?,
            15
        );
        assert_eq!(
            filtered_count(&set, "published_filter[published]=0", "frontend").await?,
            21
        );
        assert_eq!(
            filtered_count(&set, "counter_filter=5500", "backend").await?,
            12
        );
        assert_eq!(
            filtered_count(&set, "counter_filter=10000", "backend").await?,
            24
        );

        assert_eq!(
            filtered_count(&set, "published_filter[published]=1", "backend").await?,
            36
        );
        assert_eq!(
            filtered_count(&set, "counter_filter=5500", "frontend").await?,
            36
        );
        assert_eq!(
            filtered_count(&set, "hidden_counter=5500", "frontend").await?,
            36
        );

        Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
    })
    .await
}

fn default_sort_fixtures() -> Vec<Fixture> {
    let mut rows: Vec<_> = (1..=7)
        .map(|id| Fixture::text(id, "the deterministic filler", ""))
        .collect();
    rows.push(Fixture::text(8, "all the first one", ""));
    rows.push(Fixture::text(9, "zulu is the greatest", ""));
    rows
}

fn explicit_sort_fixtures() -> Vec<Fixture> {
    let mut rows = vec![Fixture {
        title: "b filler the first",
        counter: 50,
        kind: Some("post"),
        created_at: "2024-02-29 12:00:00",
        ..Fixture::text(1, "", "")
    }];
    for id in 2..=11 {
        rows.push(Fixture {
            title: "b filler deterministic",
            counter: 50,
            kind: Some("post"),
            created_at: "2024-02-29 12:00:00",
            ..Fixture::text(id, "", "")
        });
    }
    rows.extend([
        Fixture {
            title: "a the first",
            counter: 100,
            kind: Some("post"),
            created_at: "2024-03-01 12:00:00",
            ..Fixture::text(12, "", "")
        },
        Fixture {
            title: "c the middle",
            counter: 1,
            kind: Some("post"),
            created_at: "2024-03-01 11:00:00",
            ..Fixture::text(13, "", "")
        },
        Fixture {
            title: "d the end",
            counter: 50,
            kind: Some("page"),
            created_at: "2024-02-23 12:00:00",
            ..Fixture::text(14, "", "")
        },
    ]);
    rows
}

#[tokio::test]
async fn default_sorts_are_replaced_by_explicit_direction_and_order() -> TestResult {
    let app = app();

    app.scope(async || {
        create_table().await?;
        insert(default_sort_fixtures()).await?;

        let set = FilterSet::new()
            .sortable(Sort::new("title", Post::title).default_direction(Direction::Desc))
            .sortable(Sort::new("created_at", Post::created_at))
            .sortable(Sort::new("counter", Post::counter));

        assert_eq!(first_title(&set, "").await?, "zulu is the greatest");
        assert_eq!(
            first_title(&set, "sort[title]=asc").await?,
            "all the first one"
        );
        assert_eq!(
            first_title(&set, "sort[]=title").await?,
            "all the first one"
        );

        db::table(TABLE).delete().await?;
        insert(explicit_sort_fixtures()).await?;

        assert_eq!(first_title(&set, "sort[title]=asc").await?, "a the first");
        assert_eq!(first_title(&set, "sort[title]=desc").await?, "d the end");
        assert_eq!(
            first_title(&set, "sort[created_at]=asc").await?,
            "d the end"
        );
        assert_eq!(
            first_title(&set, "sort[created_at]=desc").await?,
            "a the first"
        );
        assert_eq!(
            first_title(&set, "sort[counter]=asc").await?,
            "c the middle"
        );
        assert_eq!(
            first_title(&set, "sort[counter]=desc").await?,
            "a the first"
        );

        Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
    })
    .await
}
