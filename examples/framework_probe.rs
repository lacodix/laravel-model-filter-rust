use laravel::{
    db::{self, Condition, col},
    model::{HasMany, Relation, model},
};

#[model]
struct Post {
    id: i64,
    tenant_id: i64,
    title: String,
    #[has_many]
    comments: HasMany<Comment>,
}

#[model]
struct Comment {
    id: i64,
    post_id: i64,
    text: String,
}

fn main() {
    let choices: Condition =
        Post::title.contains("bird") | Post::comments.exists_where(Comment::text.contains("bird"));
    let _query = Post::query().filter(Post::tenant_id.eq(7)).filter(choices);
    let _date = col("created_at").date();
    let _false = db::any(Vec::<Condition>::new());
}
