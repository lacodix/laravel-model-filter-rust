use lacodix_laravel_model_filter::{
    DEFAULT_GROUP, Filter, FilterSet, Input, NumericMode, SearchField, SearchMode, SelectMode,
    Sort, TextMode,
};
use laravel::{Application, db, model::model};
use serde::Deserialize;

#[model]
struct Post {
    id: i64,
    title: String,
    content: String,
    #[column("type")]
    kind: Option<String>,
    counter: i64,
    published: bool,
}

#[derive(Deserialize)]
struct Fixture {
    posts: Vec<Row>,
    cases: Vec<Case>,
}
#[derive(Deserialize)]
struct Row {
    id: i64,
    title: String,
    content: String,
    #[serde(rename = "type")]
    kind: Option<String>,
    counter: i64,
    published: bool,
}
#[derive(Deserialize)]
struct Case {
    query: String,
    ids: Vec<i64>,
}

#[tokio::test]
async fn shared_listing_fixture() -> laravel::Result<()> {
    let fixture: Fixture = serde_json::from_str(include_str!("fixtures/listing.json")).unwrap();
    Application::configure().for_testing("./").with_env("DB_CONNECTION", "sqlite")
        .with_env("DATABASE_URL", "sqlite::memory:").create().scope(async || {
            db::query!("create table posts (id integer primary key, title text, content text, type text, counter integer, published boolean)").statement().await?;
            for row in fixture.posts {
                db::query!("insert into posts values ({row.id}, {row.title}, {row.content}, {row.kind}, {row.counter}, {row.published})").statement().await?;
            }
            let choices = [("post".into(), "Post".into(), "post"), ("page".into(), "Page".into(), "page")];
            let set = FilterSet::new()
                .filter(Filter::text("starts_with", Post::title, TextMode::StartsWith))
                .filter(Filter::text("equals", Post::title, TextMode::Equal))
                .filter(Filter::numeric("counter_lower_filter", Post::counter, NumericMode::AtMost, None, None))
                .filter(Filter::options("boolfilter", [("published".into(), Post::published)]))
                .filter(Filter::select("type_nullable_multi", Post::kind, SelectMode::Contains, choices.clone(), Some("None")))
                .filter(Filter::select("type_multi", Post::kind, SelectMode::Contains, choices, None))
                .searchable(SearchField::new("title", Post::title, SearchMode::Like))
                .searchable(SearchField::new("content", Post::content, SearchMode::Like))
                .sortable(Sort::new("title", Post::title))
                .sortable(Sort::new("counter", Post::counter));
            for case in fixture.cases {
                let input = Input::from_query(&case.query).unwrap();
                let query = set.apply(Post::query(), &input, DEFAULT_GROUP).unwrap().order_by(Post::id);
                assert_eq!(query.pluck(Post::id).await?, case.ids, "{}", case.query);
            }
            Ok(())
        }).await
}
