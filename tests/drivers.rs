use lacodix_laravel_model_filter::{
    Config, DEFAULT_GROUP, Filter, FilterSet, Input, Logic, NumericMode, SearchField, SearchMode,
    Sort, TextMode,
};
use laravel::{
    Application, db,
    model::{HasMany, model},
    time::Timestamp,
};

#[model]
struct DriverItem {
    id: i64,
    tenant_id: i64,
    title: String,
    score: i64,
    created_at: Timestamp,
    #[has_many]
    notes: HasMany<DriverNote>,
}

#[model]
struct DriverNote {
    id: i64,
    driver_item_id: i64,
    name: String,
}

#[tokio::test]
async fn sqlite() -> laravel::Result<()> {
    test_driver("sqlite", "sqlite::memory:").await
}

#[cfg(feature = "database-postgres")]
#[tokio::test]
#[ignore = "requires LMF_POSTGRES_URL for a disposable database"]
async fn postgres() -> laravel::Result<()> {
    test_driver(
        "postgres",
        &std::env::var("LMF_POSTGRES_URL").expect("set LMF_POSTGRES_URL"),
    )
    .await
}

#[cfg(feature = "database-mysql")]
#[tokio::test]
#[ignore = "requires LMF_MYSQL_URL for a disposable database"]
async fn mysql() -> laravel::Result<()> {
    test_driver(
        "mysql",
        &std::env::var("LMF_MYSQL_URL").expect("set LMF_MYSQL_URL"),
    )
    .await
}

#[cfg(feature = "database-mysql")]
#[tokio::test]
#[ignore = "requires LMF_MARIADB_URL for a disposable database"]
async fn mariadb() -> laravel::Result<()> {
    test_driver(
        "mariadb",
        &std::env::var("LMF_MARIADB_URL").expect("set LMF_MARIADB_URL"),
    )
    .await
}

async fn test_driver(driver: &str, url: &str) -> laravel::Result<()> {
    let app = Application::configure()
        .for_testing("./")
        .with_env("DB_CONNECTION", driver)
        .with_env("DATABASE_URL", url)
        .create();
    app.scope(async || {
        db::query!("create table driver_items (id bigint primary key, tenant_id bigint not null, title varchar(80) not null, score bigint not null, created_at timestamp not null)").statement().await?;
        db::query!("create table driver_notes (id bigint primary key, driver_item_id bigint not null, name varchar(80) not null)").statement().await?;
        let result = run_cases().await;
        db::query!("drop table driver_notes").statement().await?;
        db::query!("drop table driver_items").statement().await?;
        result
    }).await
}

async fn run_cases() -> laravel::Result<()> {
    db::query!("insert into driver_items values (1, 7, '100%_', 10, '2026-03-04 10:11:12'), (2, 7, '100XY', 20, '2026-03-04 00:00:00'), (3, 8, '100%_', 10, '2026-03-04 10:11:12'), (4, 7, 'Else', 1, '2026-03-05 00:00:00')").statement().await?;
    db::query!("insert into driver_notes values (1, 1, 'Robin'), (2, 2, 'Robin'), (3, 3, 'Robin')")
        .statement()
        .await?;
    let set = FilterSet::new()
        .config(Config {
            literal_search: true,
            ..Config::default()
        })
        .group_with(
            "listing",
            Logic::Any,
            [
                Filter::date("day", DriverItem::created_at.expr(), NumericMode::Equal),
                Filter::numeric("min", DriverItem::score, NumericMode::AtLeast, None, None),
            ],
        )
        .searchable(SearchField::new(
            "title",
            DriverItem::title,
            SearchMode::Like,
        ))
        .searchable(
            SearchField::new("notes.name", DriverNote::name, SearchMode::StartsWith).related(
                lacodix_laravel_model_filter::Link::<DriverItem, _>::new(DriverItem::notes),
            ),
        )
        .sortable(Sort::new("score", DriverItem::score));
    for (wire, expected) in [
        ("day=2026-03-04&min=50&search=100%25_", vec![1]),
        (
            "day=2026-03-04&search=Rob&search_for[notes.name]=starts_with&sort[score]=desc",
            vec![2, 1],
        ),
        (
            "search=rob&search_for[notes.name]=starts_with&sort[score]=desc",
            vec![2, 1],
        ),
        ("search=rob&search_for[notes.name]=starts_with_case", vec![]),
    ] {
        let query = set
            .apply(
                DriverItem::query().filter(DriverItem::tenant_id.eq(7)),
                &Input::from_query(wire).unwrap(),
                "listing",
            )
            .unwrap();
        assert_eq!(query.pluck(DriverItem::id).await?, expected, "{wire}");
    }
    assert!(matches!(
        set.prepare(&Input::from_query("search[]=Robin").unwrap(), DEFAULT_GROUP),
        Err(lacodix_laravel_model_filter::Error::InvalidQueryOption)
    ));
    check_json_null_filter().await?;
    Ok(())
}

async fn check_json_null_filter() -> laravel::Result<()> {
    db::query!("alter table driver_items add column payload json")
        .statement()
        .await?;
    db::query!(r#"update driver_items set payload = '{{"status":null}}' where id = 1"#)
        .statement()
        .await?;
    db::query!(r#"update driver_items set payload = '{{"status":"null"}}' where id = 2"#)
        .statement()
        .await?;
    db::query!("update driver_items set payload = '{{}}' where id = 4")
        .statement()
        .await?;

    let filters = FilterSet::<DriverItem>::new().filter(Filter::text_expr(
        "status",
        db::col("payload->status"),
        TextMode::Equal,
    ));
    let query = filters
        .apply(
            DriverItem::query().filter(DriverItem::tenant_id.eq(7)),
            &Input::from_query("status=null").unwrap(),
            DEFAULT_GROUP,
        )
        .unwrap();
    assert_eq!(query.pluck(DriverItem::id).await?, [2]);
    Ok(())
}
