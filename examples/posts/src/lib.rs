//! A small migration of a FastAPI posts service. The pool is created once
//! and lives as long as the router.
use axum::{Router, http::StatusCode};
use fastrust::{extra::HttpError, prelude::*};
use sqlx::{
    FromRow, SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};
use std::str::FromStr;

pub async fn connect(url: &str) -> Result<SqlitePool, sqlx::Error> {
    let options = SqliteConnectOptions::from_str(url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal);
    let pool = SqlitePoolOptions::new()
        .max_connections(if url.contains(":memory:") { 1 } else { 4 })
        .connect_with(options)
        .await?;
    sqlx::query(include_str!("schema.sql"))
        .execute(&pool)
        .await?;
    Ok(pool)
}

#[derive(Deserialize, JsonSchema, Validate)]
#[serde(deny_unknown_fields)]
struct NewPost {
    #[validate(length(min = 1, max = 180))]
    title: String,
    #[validate(length(min = 1, max = 80))]
    author: String,
}

#[derive(Serialize, JsonSchema, FromRow)]
struct Post {
    id: i64,
    title: String,
    author: String,
    likes: i64,
}

#[derive(Deserialize, JsonSchema, Validate)]
struct Page {
    #[serde(default)]
    #[validate(range(min = 0))]
    offset: i64,
    #[serde(default = "page_size")]
    #[validate(range(min = 1, max = 100))]
    limit: i64,
}
fn page_size() -> i64 {
    10
}

#[derive(Serialize, JsonSchema)]
struct Problem {
    detail: String,
}

fn db_error(error: sqlx::Error) -> HttpError {
    eprintln!("Query failed: {error}");
    HttpError::new(StatusCode::INTERNAL_SERVER_ERROR, "Database unavailable")
}

/// Create a post.
#[post("/posts", status = 201, responses = [(500, Json<Problem>)])]
async fn create_post(
    Extension(pool): Extension<SqlitePool>,
    ValidatedJson(input): ValidatedJson<NewPost>,
) -> Result<Json<Post>, HttpError> {
    let row = sqlx::query_as(
        "INSERT INTO posts (title, author) VALUES (?, ?) RETURNING id, title, author, likes",
    )
    .bind(input.title)
    .bind(input.author)
    .fetch_one(&pool)
    .await
    .map_err(db_error)?;
    Ok(Json(row))
}

/// List posts, newest first.
#[get("/posts", responses = [(500, Json<Problem>)])]
async fn list_posts(
    Extension(pool): Extension<SqlitePool>,
    ValidatedQuery(page): ValidatedQuery<Page>,
) -> Result<Json<Vec<Post>>, HttpError> {
    let rows = sqlx::query_as(
        "SELECT id, title, author, likes FROM posts ORDER BY id DESC LIMIT ? OFFSET ?",
    )
    .bind(page.limit)
    .bind(page.offset)
    .fetch_all(&pool)
    .await
    .map_err(db_error)?;
    Ok(Json(rows))
}

/// Add one like and return the updated post.
#[post("/posts/{id}/likes", responses = [(404, Json<Problem>), (500, Json<Problem>)])]
async fn like_post(
    Extension(pool): Extension<SqlitePool>,
    Path(id): Path<i64>,
) -> Result<Json<Post>, HttpError> {
    let row = sqlx::query_as(
        "UPDATE posts SET likes = likes + 1 WHERE id = ? RETURNING id, title, author, likes",
    )
    .bind(id)
    .fetch_optional(&pool)
    .await
    .map_err(db_error)?
    .ok_or_else(|| HttpError::new(StatusCode::NOT_FOUND, "Post not found"))?;
    Ok(Json(row))
}

pub fn app(pool: SqlitePool) -> Router {
    let posts = ApiRouter::new()
        .tag("posts")
        .route(list_posts())
        .route(create_post())
        .route(like_post());
    FastRust::new("Posts", "1.0.0")
        .include_router("/v1", posts)
        .into_router()
        .layer(Extension(pool))
}
