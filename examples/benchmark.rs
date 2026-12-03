//! Reproducible, dependency-free benchmark; see docs/benchmarks.md.
use std::{hint::black_box, time::Instant};

use lacodix_laravel_model_filter::{
    DEFAULT_GROUP, Filter, FilterSet, Input, Link, Logic, NumericMode, SearchField, SearchMode,
    Sort, TextMode,
};
use laravel::{
    Application, db,
    model::{HasMany, model},
};

#[model]
struct BenchItem {
    id: i64,
    tenant_id: i64,
    score: i64,
    title: String,
    #[has_many]
    notes: HasMany<BenchNote>,
}

#[model]
struct BenchNote {
    id: i64,
    bench_item_id: i64,
    body: String,
}

const COMPLEX: &str =
    "score[]=10&score[]=20&title=needle&note=bird&search=needle+bird&sort[score]=desc";

fn measure(label: &str, loops: usize, mut run: impl FnMut()) {
    for _ in 0..50 {
        run();
    }
    let start = Instant::now();
    for _ in 0..loops {
        run();
    }
    println!(
        "{label}: {:.1} ns/op ({loops} iterations)",
        start.elapsed().as_secs_f64() * 1e9 / loops as f64
    );
}

#[tokio::main]
async fn main() -> laravel::Result<()> {
    let set = FilterSet::new()
        .filter(Filter::numeric(
            "min",
            BenchItem::score,
            NumericMode::AtLeast,
            None,
            None,
        ))
        .group_with(
            "listing",
            Logic::Any,
            [
                Filter::numeric("score", BenchItem::score, NumericMode::Between, None, None),
                Filter::text("title", BenchItem::title, TextMode::Contains),
                Filter::text("note", BenchNote::body, TextMode::Contains).related(Link::<
                    BenchItem,
                    _,
                >::new(
                    BenchItem::notes,
                )),
            ],
        )
        .searchable(SearchField::new(
            "title",
            BenchItem::title,
            SearchMode::ContainsAll,
        ))
        .sortable(Sort::new("score", BenchItem::score));
    let small = Input::from_query("min=15").unwrap();
    let complex = Input::from_query(COMPLEX).unwrap();
    let large = (0..1000)
        .map(|i| format!("ignored{i}[]=value%20{i}"))
        .collect::<Vec<_>>()
        .join("&");
    measure("parse/compact", 20_000, || {
        black_box(Input::from_query(black_box(COMPLEX)).unwrap());
    });
    measure("parse/1000 pairs", 300, || {
        black_box(Input::from_query(black_box(&large)).unwrap());
    });
    for (name, input, group) in [
        ("prepare/one filter", &small, DEFAULT_GROUP),
        (
            "prepare/group + search + sort + relation",
            &complex,
            "listing",
        ),
    ] {
        measure(name, 20_000, || {
            black_box(set.prepare(black_box(input), group).unwrap());
        });
    }

    let app = Application::configure()
        .for_testing("./")
        .with_env("DB_CONNECTION", "sqlite")
        .with_env("DATABASE_URL", "sqlite::memory:")
        .create();
    app.scope(async || {
        db::query!("create table bench_items (id integer primary key, tenant_id integer, score integer, title text)").statement().await?;
        db::query!("create table bench_notes (id integer primary key, bench_item_id integer, body text)").statement().await?;
        db::query!("create index bench_items_tenant on bench_items (tenant_id)").statement().await?;
        db::query!("create index bench_notes_item on bench_notes (bench_item_id)").statement().await?;
        db::query!("with recursive seq(n) as (select 1 union all select n+1 from seq where n < 20000) insert into bench_items select n, (n/97)%8, n%100, case when n%5=0 then 'needle bird' else 'other' end from seq").statement().await?;
        db::query!("insert into bench_notes select id,id,case when id%7=0 then 'bird' else 'other' end from bench_items").statement().await?;
        let base = || BenchItem::query().filter(BenchItem::tenant_id.eq(3)).limit(50);
        let plan = set.prepare(&complex, "listing").unwrap();
        measure("apply + compile only", 10_000, || { black_box(plan.apply_ref(base()).to_sql().unwrap()); });
        for (label, conditioned) in [("sqlite/native base", false), ("sqlite/prepared relation listing", true)] {
            for _ in 0..3 {
                let query = if conditioned { plan.apply_ref(base()) } else { base() };
                black_box(query.pluck(BenchItem::id).await?);

            }
            let start = Instant::now();
            for _ in 0..100 {
                let query = if conditioned { plan.apply_ref(base()) } else { base() };
                black_box(query.pluck(BenchItem::id).await?);
            }
            println!("{label}: {:.1} us/op (100 iterations, 20000 parent and 20000 child rows)", start.elapsed().as_secs_f64() * 1e4);
        }
        Ok(())
    }).await
}
