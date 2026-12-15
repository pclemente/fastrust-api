//! HTTP-only counterpart to reference.py. See cases.py for the shared contract.
use fastrust::{http::StatusCode, prelude::*};
use std::{io, thread};
use tokio::net::TcpListener;

fn default_limit() -> u32 {
    20
}

#[derive(Deserialize, JsonSchema, Validate)]
struct Filters {
    #[serde(default = "default_limit")]
    #[validate(range(min = 1, max = 100))]
    limit: u32,
    #[serde(default)]
    tags: Vec<String>,
}

#[derive(Deserialize, JsonSchema)]
struct Trace {
    #[serde(rename = "x-trace")]
    trace: String,
}

#[derive(Deserialize, JsonSchema)]
struct Preferences {
    theme: Option<String>,
}

#[derive(Serialize, JsonSchema)]
struct Lookup {
    id: u32,
    limit: u32,
    tags: Vec<String>,
    trace: String,
    theme: Option<String>,
}

#[get("/presses/{id}", operation_id = "lookup")]
async fn lookup(
    Path(id): Path<u32>,
    ValidatedQuery(filters): ValidatedQuery<Filters>,
    Header(headers): Header<Trace>,
    Cookie(cookies): Cookie<Preferences>,
) -> Json<Lookup> {
    Json(Lookup {
        id,
        limit: filters.limit,
        tags: filters.tags,
        trace: headers.trace,
        theme: cookies.theme,
    })
}

#[derive(Deserialize, JsonSchema, Validate)]
#[serde(deny_unknown_fields)]
struct Sheet {
    #[validate(range(min = 1, max = 100))]
    copies: u32,
}

#[derive(Deserialize, JsonSchema, Validate)]
#[serde(deny_unknown_fields)]
struct Job {
    #[serde(rename = "displayName")]
    display_name: String,
    #[validate(nested)]
    sheets: Vec<Sheet>,
    // This input-only field must not appear in the response contract or payload.
    internal_note: Option<String>,
}

#[derive(Serialize, JsonSchema)]
struct Receipt {
    title: String,
    copies: u64,
}

#[post("/jobs", status = 201, operation_id = "create_job")]
async fn create_job(ValidatedJson(job): ValidatedJson<Job>) -> Json<Receipt> {
    drop(job.internal_note);
    Json(Receipt {
        title: job.display_name,
        copies: job.sheets.iter().map(|p| u64::from(p.copies)).sum(),
    })
}

#[derive(Deserialize, JsonSchema)]
struct Rename {
    #[serde(default)]
    name: PatchField<String>,
}

#[patch("/jobs/{id}", operation_id = "rename_job")]
async fn rename_job(Path(_): Path<u32>, Json(patch): Json<Rename>) -> Json<Option<String>> {
    Json(match patch.name {
        PatchField::Missing => Some("old name".to_owned()),
        PatchField::Null => None,
        PatchField::Value(name) => Some(name),
    })
}

#[delete("/jobs/{id}", status = 204, operation_id = "remove_job")]
async fn remove_job(Path(_): Path<u32>) {}

#[derive(Deserialize, Serialize, JsonSchema, Validate)]
struct Label {
    #[validate(length(min = 1, max = 30))]
    name: String,
}
#[post("/labels", operation_id = "read_label")]
async fn read_label(ValidatedForm(label): ValidatedForm<Label>) -> Json<Label> {
    Json(label)
}

#[get("/labels", operation_id = "find_label")]
async fn find_label(ValidatedForm(label): ValidatedForm<Label>) -> Json<Label> {
    Json(label)
}

#[derive(Deserialize, JsonSchema)]
struct Revision {
    #[serde(rename = "x-revision")]
    _revision: u32,
}

#[get("/preflight", status = 204, dependencies = [Header<Revision>], operation_id = "preflight")]
async fn preflight() -> StatusCode {
    StatusCode::NO_CONTENT
}

#[get("/credential-kind", operation_id = "credential_kind")]
async fn credential_kind(_: Basic) -> Json<&'static str> {
    Json("basic")
}

#[get("/worker/{id}", operation_id = "worker")]
fn worker(
    Path(id): Path<u32>,
    Extension(event_loop): Extension<thread::ThreadId>,
) -> Json<(u32, bool)> {
    Json((id, thread::current().id() != event_loop))
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let routes = ApiRouter::new()
        .tag("printing")
        .route(lookup())
        .route(create_job())
        .route(rename_job())
        .route(remove_job())
        .route(read_label())
        .route(find_label())
        .route(preflight())
        .route(credential_kind())
        .route(worker());
    let api = FastRust::new("Conformance", "1").include_router("/v1", routes);
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port_file =
        std::env::var_os("PORT_FILE").ok_or_else(|| io::Error::other("set PORT_FILE"))?;
    std::fs::write(port_file, listener.local_addr()?.port().to_string())?;
    fastrust::axum::serve(
        listener,
        api.into_router().layer(Extension(thread::current().id())),
    )
    .await
}
