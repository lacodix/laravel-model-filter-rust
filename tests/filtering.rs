use lacodix_laravel_model_filter::{
    DEFAULT_GROUP, Error, Filter, FilterSet, Input, NumericMode, TextMode, Validation,
};
use laravel::{Application, db, db::col, model::model};

#[model]
struct Item {
    id: i64,
    tenant_id: i64,
    title: String,
    score: i64,
    featured: bool,
}

#[tokio::test]
async fn applies_typed_filters_without_replacing_the_callers_scope() -> laravel::Result<()> {
    let app = Application::configure()
        .for_testing("./")
        .with_env("DB_CONNECTION", "sqlite")
        .with_env("DATABASE_URL", "sqlite::memory:")
        .create();
    app.scope(async || {
        db::query!("create table items (id integer primary key, tenant_id integer, title text, score integer, featured boolean)").statement().await?;
        db::query!("insert into items values (1, 7, 'bird''s nest', 5, true), (2, 7, 'owl', 10, true), (3, 8, 'bird''s nest', 5, true), (4, 7, 'bird', 5, false)").statement().await?;
        let filters = FilterSet::<Item>::new()
            .filter(Filter::text("title", Item::title, TextMode::Contains))
            .filter(Filter::numeric("score", Item::score, NumericMode::Outside, None, None))
            .filter(Filter::boolean("featured", Item::featured))
            .filter(Filter::custom("choice", |_: &serde_json::Value| Ok(Some(Item::id.eq(1_i64) | Item::id.eq(3_i64)))));
        let input = Input::from_query("title=bird%27s&score[]=6&score[]=12&featured=1&choice=yes&unexpected=8").unwrap();
        let plan = filters.prepare(&input, DEFAULT_GROUP).unwrap();
        assert_eq!(plan.query_names().collect::<Vec<_>>(), ["title", "score", "featured", "choice"]);
        let query = plan.apply(Item::query().filter(Item::tenant_id.eq(7_i64)));
        let sql = query.to_sql()?;
        assert!(!sql.text().contains("bird's"));
        assert_eq!(sql.bindings(), &[
            db::Value::from(7_i64), db::Value::from("%bird's%"), db::Value::from(6_i64),
            db::Value::from(12_i64), db::Value::from(true), db::Value::from(1_i64), db::Value::from(3_i64),
        ]);
        let ids = query.pluck(Item::id).await?;
        assert_eq!(ids, [1]);
        let empty = filters.prepare(&Input::from_query("title%5B%5D=bird").unwrap(), DEFAULT_GROUP).unwrap();
        assert!(empty.is_empty());
        let _native = col("items.score").ge(0);
        Ok(())
    }).await
}

#[test]
fn group_visibility_and_strict_validation_are_request_local() {
    let set = FilterSet::<Item>::new()
        .filter(Filter::boolean("flag", Item::featured).validation(Validation::Reject))
        .group(
            "admin",
            [Filter::boolean("secret", Item::featured).visible(false)],
        );
    let bad = Input::from_query("flag[broken]=1&secret=1").unwrap();
    assert!(matches!(
        set.prepare(&bad, "absent"),
        Err(Error::InvalidFilter { .. })
    ));
    assert!(set.prepare(&bad, "admin").unwrap().is_empty());
    assert!(matches!(
        set.strict_groups(true).prepare(&bad, "absent"),
        Err(Error::UnknownGroup)
    ));
}
