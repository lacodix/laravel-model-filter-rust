//! Optional console scaffolding for a typed filter catalog.

use laravel::{
    console::{Console, command},
    container::Registrar,
    foundation::ServiceProvider,
};

/// Registers `make:filter` for the host application.
#[derive(Clone, Copy, Debug, Default)]
pub struct FilterScaffolding;

impl ServiceProvider for FilterScaffolding {
    fn register(&self, app: &mut Registrar) {
        app.discover(env!("CARGO_CRATE_NAME"));
    }
}

/// Print a filter declaration to stdout without writing to the source tree.
#[command("make:filter")]
async fn make_filter(
    /// custom, text, boolean, options, numeric, date, select, enum, belongs-to, many, timeframe, or trash
    kind: String,
    console: &mut Console,
) -> u8 {
    let source = match kind.as_str() {
        "custom" => {
            r#"Filter::<Post>::custom("published_only", |value| {
    if value.as_str() != Some("yes") { return Err(InvalidValue); }
    Ok(Some(Post::published.eq(true)))
})"#
        }
        "text" | "string" => r#"Filter::text("title", Post::title, TextMode::Contains)"#,
        "boolean" => r#"Filter::boolean("published", Post::published)"#,
        "options" | "option" => {
            r#"Filter::options("flags", [("published".into(), Post::published)])"#
        }
        "numeric" => r#"Filter::numeric("score", Post::score, NumericMode::Between, None, None)"#,
        "date" => r#"Filter::date("created", Post::created_at.expr(), NumericMode::Equal)"#,
        "select" | "enum" => {
            r#"Filter::select("status", Post::status, SelectMode::Equal,
    [("draft".into(), "Draft".into(), "draft")], None)"#
        }
        "belongs-to" => {
            r#"Filter::select("owner", Post::owner_id, SelectMode::Equal, allowed_owners, None)"#
        }
        "many" | "belongs-to-many" => {
            r#"Filter::belongs_to_many("tag", Post::tags, Tag::id, SelectMode::Contains, allowed_tags)"#
        }
        "timeframe" => {
            r#"Filter::timeframe("tag", Post::tags, Tag::id, SelectMode::Contains, allowed_tags,
    PivotWindow::timestamp(PostTag::starts_at, PostTag::ends_at, TimeframePrecision::Month))"#
        }
        "trash" => {
            r#"TrashMode::from_input(&input, "trash", can_view_archive)?.apply(base, Post::deleted_at)"#
        }
        _ => {
            console.error("Choose custom, text, boolean, options, numeric, date, select, enum, belongs-to, many, timeframe, or trash.");
            return 2;
        }
    };
    console.line(source);
    0
}
