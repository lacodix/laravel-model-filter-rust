use lacodix_laravel_model_filter::{
    Config, DEFAULT_GROUP, Filter, FilterSet, Input, Link, PivotWindow, SearchField, SearchMode,
    SelectMode, TimeframePrecision, TrashMode,
};
use laravel::{
    Application, db,
    model::{BelongsTo, BelongsToMany, HasMany, Relation, join_row, model},
    time::Timestamp,
};

#[model]
struct Person {
    id: i64,
    tenant_id: i64,
    name: String,
    archived_at: Option<String>,
    #[has_many]
    notes: HasMany<Note>,
    #[belongs_to_many]
    labels: BelongsToMany<Label, LabelPerson>,
}

#[model]
struct Note {
    id: i64,
    person_id: i64,
    author_id: i64,
    #[belongs_to(foreign_key = "author_id")]
    author: BelongsTo<Author>,
}

#[model]
struct Author {
    id: i64,
    name: String,
}
#[model]
struct Label {
    id: i64,
    name: String,
}
#[join_row(table = "label_person")]
struct LabelPerson {
    started_at: Option<Timestamp>,
    ended_at: Option<Timestamp>,
}

fn app() -> Application {
    Application::configure()
        .for_testing("./")
        .with_env("DB_CONNECTION", "sqlite")
        .with_env("DATABASE_URL", "sqlite::memory:")
        .create()
}

async fn setup() -> laravel::Result<()> {
    db::query!("create table people (id integer primary key, tenant_id integer, name text, archived_at text)").statement().await?;
    db::query!("create table authors (id integer primary key, name text)")
        .statement()
        .await?;
    db::query!("create table notes (id integer primary key, person_id integer, author_id integer)")
        .statement()
        .await?;
    db::query!("create table labels (id integer primary key, name text)")
        .statement()
        .await?;
    db::query!("create table label_person (label_id integer, person_id integer, started_at text, ended_at text)").statement().await?;
    db::query!("insert into people values (1, 7, 'ordinary', null), (2, 7, '100%_', '2022-07-12'), (3, 8, '100%_', null), (4, 7, '100xy', null)").statement().await?;
    db::query!("insert into authors values (1, 'Dot Jr. '), (2, 'Other')")
        .statement()
        .await?;
    db::query!("insert into notes values (1, 1, 1), (2, 2, 2), (3, 3, 1)")
        .statement()
        .await?;
    db::query!("insert into labels values (1, 'Garden'), (2, 'Other')")
        .statement()
        .await?;
    db::query!(
        "insert into label_person values (1, 1, null, null), (2, 2, null, null), (1, 3, null, null)"
    )
    .statement()
    .await?;
    let started: Timestamp = "2022-07-31T23:59:59.5Z".parse().unwrap();
    db::query!("insert into label_person values (1, 2, {started}, null)")
        .statement()
        .await?;
    Ok(())
}

#[tokio::test]
async fn nested_relation_filter_and_search_preserve_parent_scope() -> laravel::Result<()> {
    app()
        .scope(async || {
            setup().await?;
            let fields = FilterSet::<Person>::new()
                .config(Config {
                    literal_search: true,
                    ..Config::default()
                })
                .filter(
                    Filter::text(
                        "author",
                        Author::name,
                        lacodix_laravel_model_filter::TextMode::StartsWith,
                    )
                    .related(Link::<Note, _>::new(Note::author))
                    .related(Link::<Person, _>::new(Person::notes)),
                )
                .searchable(SearchField::new("name", Person::name, SearchMode::Like))
                .searchable(SearchField::custom("notes.author.name", |text| {
                    let author = SearchField::new("name", Author::name, SearchMode::Like);
                    Ok(author
                        .condition(text)?
                        .map(|p| Person::notes.exists_where(Note::author.exists_where(p))))
                }));
            for (query, expected) in [
                ("author=Dot", vec![1]),
                ("search=Dot&search_for=notes.author.name", vec![1]),
                ("search=100%25_", vec![2]),
                ("search=100%25_&search_for=name", vec![2]),
            ] {
                let ids = fields
                    .prepare(&Input::from_query(query).unwrap(), DEFAULT_GROUP)
                    .unwrap()
                    .apply(Person::query().filter(Person::tenant_id.eq(7)))
                    .order_by(Person::id)
                    .pluck(Person::id)
                    .await?;
                assert_eq!(ids, expected, "{query}");
            }
            Ok(())
        })
        .await
}

#[tokio::test]
async fn pivot_modes_use_native_correlation_and_distinguish_period_from_instant()
-> laravel::Result<()> {
    let app = app();
    let now: Timestamp = "2022-07-10T12:34:56Z".parse().unwrap();
    app.travel_to(now).freeze_time();
    app.scope(async || {
        setup().await?;
        let choices = [("1".into(), "Garden".into(), 1_i64), ("2".into(), "Other".into(), 2_i64)];
        let set = FilterSet::<Person>::new()
            .filter(Filter::belongs_to_many("tags", Person::labels, Label::id, SelectMode::NotContains, choices.clone()))
            .filter(Filter::timeframe("label", Person::labels, Label::id, SelectMode::Equal, choices,
                PivotWindow::timestamp(LabelPerson::started_at, LabelPerson::ended_at, TimeframePrecision::Month)));
        for (query, expected) in [
            ("tags=1", vec![4]), ("label[mode]=current&label[values]=1", vec![1, 2]),
            ("label[mode]=not_current&label[values]=1", vec![2, 4]), ("label[mode]=not_current", vec![4]),
            ("label[mode]=never", vec![4]), ("label[mode]=ever&label[values]=1", vec![1, 2]),
            ("label[mode]=start_in_timeframe&label[from]=2022-07&label[to]=2022-07&label[values]=1", vec![2]),
            ("label[mode]=end_in_timeframe&label[from]=2022-07&label[to]=2022-07&label[values]=1", vec![]),
            ("label[mode]=current&label[values]=", vec![1, 2, 4]),
            ("label[mode]=&label[from]=&label[to]=", vec![1, 2, 4]),
        ] {
            let ids = set.prepare(&Input::from_query(query).unwrap(), DEFAULT_GROUP).unwrap()
                .apply(Person::query().filter(Person::tenant_id.eq(7))).order_by(Person::id).pluck(Person::id).await?;
            assert_eq!(ids, expected, "{query}");
        }
        for (query, expected) in [("", vec![1, 4]), ("trash=with_trashed", vec![1, 2, 4]), ("trash=only_trashed", vec![2])] {
            let input = Input::from_query(query).unwrap();
            let mode = TrashMode::from_input(&input, "trash", true).unwrap();
            let ids = mode.apply(Person::query().filter(Person::tenant_id.eq(7)), Person::archived_at)
                .order_by(Person::id).pluck(Person::id).await?;
            assert_eq!(ids, expected, "{query}");
        }
        Ok(())
    }).await
}

#[tokio::test]
async fn civil_timeframe_at_max_preserves_its_lower_bound_and_selection() -> laravel::Result<()> {
    app().scope(async || {
        setup().await?;
        db::query!("delete from label_person").statement().await?;
        let late: laravel::time::civil::DateTime = "9999-12-31T12:00:00".parse().unwrap();
        let early: laravel::time::civil::DateTime = "9999-12-30T12:00:00".parse().unwrap();
        db::query!("insert into label_person values (1, 1, {late}, {late}), (1, 2, {early}, {early}), (2, 4, {late}, {late})").statement().await?;
        let set = FilterSet::new().filter(Filter::timeframe("label", Person::labels, Label::id,
            SelectMode::Equal, [("1".into(), "One".into(), 1_i64)], PivotWindow::civil_expressions(
                LabelPerson::started_at.expr(), LabelPerson::ended_at.expr(), TimeframePrecision::Day)));
        for mode in ["timeframe", "start_in_timeframe", "end_in_timeframe"] {
            let input = Input::from_query(&format!("label[mode]={mode}&label[from]=9999-12-31&label[to]=9999-12-31&label[values]=1")).unwrap();
            let query = set.apply(Person::query().filter(Person::tenant_id.eq(7)), &input, DEFAULT_GROUP).unwrap();
            assert_eq!(query.order_by(Person::id).pluck(Person::id).await?, [1], "{mode}");
        }
        Ok(())
    }).await
}

#[derive(serde::Deserialize)]
struct TimeframeFixture {
    now: String,
    ranges: Vec<(Option<String>, Option<String>)>,
    cases: Vec<(String, u64)>,
}

#[tokio::test]
async fn timeframe_matches_all_php_period_oracles() -> laravel::Result<()> {
    let fixture: TimeframeFixture =
        serde_json::from_str(include_str!("fixtures/timeframes.json")).unwrap();
    let app = app();
    app.travel_to(fixture.now.parse::<Timestamp>().unwrap())
        .freeze_time();
    app.scope(async || {
        setup().await?;
        db::query!("delete from people").statement().await?;
        db::query!("delete from label_person").statement().await?;
        let timestamp = |value: String| format!("{value}T00:00:00Z").parse::<Timestamp>().unwrap();
        for (index, (start, end)) in fixture.ranges.into_iter().enumerate() {
            let id = (index as i64) + 1;
            let (start, end) = (start.map(timestamp), end.map(timestamp));
            db::query!("insert into people values ({id}, 7, 'with tag', null)")
                .statement()
                .await?;
            db::query!("insert into label_person values (1, {id}, {start}, {end})")
                .statement()
                .await?;
        }
        db::query!("insert into people values (25, 7, 'other tag', null), (26, 7, 'no tag', null)")
            .statement()
            .await?;
        db::query!("insert into label_person values (2, 25, null, null)")
            .statement()
            .await?;
        let mut set = FilterSet::<Person>::new();
        for (name, precision) in [
            ("day", TimeframePrecision::Day),
            ("month", TimeframePrecision::Month),
            ("year", TimeframePrecision::Year),
        ] {
            set = set.filter(Filter::timeframe(
                name,
                Person::labels,
                Label::id,
                SelectMode::Equal,
                [
                    ("1".into(), "One".into(), 1_i64),
                    ("2".into(), "Two".into(), 2_i64),
                ],
                PivotWindow::timestamp(LabelPerson::started_at, LabelPerson::ended_at, precision),
            ));
        }
        for (wire, expected) in fixture.cases {
            let input = Input::from_query(&wire).unwrap();
            let query = set
                .apply(
                    Person::query().filter(Person::tenant_id.eq(7)),
                    &input,
                    DEFAULT_GROUP,
                )
                .unwrap();
            assert_eq!(query.count().await?, expected, "{wire}");
        }
        Ok(())
    })
    .await
}
