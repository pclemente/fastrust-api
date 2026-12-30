//! Counterpart to reference.py. Compare the HTTP and MCP contracts in run.py.
use fastrust_inventory as inventory;

use fastrust::{
    axum::response::{IntoResponse, Sse, sse::Event},
    extra::RequestScoped,
    http::StatusCode,
    model_types::NaiveDateTime,
    prelude::*,
};
use futures_util::stream::{self, BoxStream};
use std::{convert::Infallible, io, thread};
use tokio::net::TcpListener;

fn default_limit() -> u32 {
    20
}

type Tags = Vec<String>;

#[derive(Deserialize, JsonSchema, Validate)]
struct Filters {
    #[serde(default = "default_limit")]
    #[validate(range(min = 1, max = 100))]
    limit: u32,
    #[serde(default)]
    tags: Tags,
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
    tags: Tags,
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

#[post("/reset", status = 205, operation_id = "reset")]
async fn reset() {}

#[post("/reset-if-empty", operation_id = "reset_if_empty", response = Json<bool>, responses = [(205, ())])]
async fn reset_if_empty() -> impl IntoResponse {
    // A length set by the application before the final status was known.
    (
        StatusCode::RESET_CONTENT,
        [("content-length", "11")],
        Json(true),
    )
}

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

#[head("/labels", status = 204, operation_id = "probe_labels")]
async fn probe_labels() {}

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

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(untagged)]
enum Copies {
    Number(#[serde(deserialize_with = "coerce::Int::<u32>::deserialize")] u32),
    Label(String),
}

fn default_copies() -> Copies {
    Copies::Label("1".into())
}

#[derive(Deserialize, JsonSchema)]
struct Schedule {
    #[serde(default = "default_copies")]
    copies: Copies,
}

#[get("/schedule/{when}", operation_id = "schedule")]
async fn schedule(
    Path(when): Path<NaiveDateTime>,
    Query(options): Query<Schedule>,
) -> Json<(NaiveDateTime, Copies)> {
    Json((when, options.copies))
}

#[derive(Deserialize, JsonSchema)]
struct Tenant {
    #[serde(rename = "x-tenant")]
    tenant: String,
}

#[derive(Serialize, JsonSchema)]
struct TenantCheck {
    value: String,
    same: bool,
}

type TenantGuard = RequestScoped<Header<Tenant>>;

#[get("/dependency", operation_id = "dependency")]
async fn dependency(a: TenantGuard, b: TenantGuard) -> Json<TenantCheck> {
    Json(TenantCheck {
        value: a.0.tenant.clone(),
        same: std::ptr::eq(&*a, &*b),
    })
}

#[get("/prices/text", operation_id = "price_text")]
async fn price_text() -> JsonLines<&'static str> {
    JsonLines::new(stream::iter(["12.34", "5.60"]))
}

// Fixed JSON numbers for a wire-format comparison. No price arithmetic.
#[get("/prices/numbers", operation_id = "price_numbers")]
async fn price_numbers() -> JsonLines<f64> {
    JsonLines::new(stream::iter([12.34, 5.6]))
}

type EventFeed<E = Infallible> = BoxStream<'static, Result<Event, E>>;

#[get("/events", operation_id = "events")]
async fn events() -> Sse<EventFeed> {
    let events = (1..=2).map(|n| Ok(Event::default().data(n.to_string())));
    Sse::new(Box::pin(stream::iter(events)))
}

// Send IDs as strings so even a JavaScript client can read every digit.
#[derive(JsonSchema)]
#[schemars(with = "String")]
struct ItemId(u64);

impl Serialize for ItemId {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

const IDS: [ItemId; 2] = [ItemId(1), ItemId(9_007_199_254_740_993)];

#[get("/item-ids", operation_id = "item_ids")]
async fn item_ids() -> JsonLines<ItemId> {
    JsonLines::new(stream::iter(IDS))
}

#[get("/item-events", operation_id = "item_events")]
async fn item_events() -> Sse<EventFeed<fastrust::axum::Error>> {
    let events = IDS.into_iter().map(|id| Event::default().json_data(id));
    Sse::new(Box::pin(stream::iter(events)))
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
        .route(reset())
        .route(reset_if_empty())
        .route(read_label())
        .route(find_label())
        .route(probe_labels())
        .route(schedule())
        .route(dependency())
        .route(price_text())
        .route(price_numbers())
        .route(events())
        .route(item_ids())
        .route(item_events().document(|op, schemas| {
            let media = &mut op["responses"]["200"]["content"]["text/event-stream"];
            let item = &mut media["schema"]["x-item-schema"];
            item["required"] = fastrust::serde_json::json!(["data"]);
            let data = &mut item["properties"]["data"];
            data["contentMediaType"] = "application/json".into();
            data["contentSchema"] = schemas.output::<ItemId>();
        }))
        .route(inventory::stock())
        .route(preflight())
        .route(credential_kind())
        .route(worker());
    let api = FastRust::new("Conformance", "1")
        .include_router("/v1", routes)
        .mcp(inventory::tools());
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let port_file =
        std::env::var_os("PORT_FILE").ok_or_else(|| io::Error::other("set PORT_FILE"))?;
    std::fs::write(port_file, listener.local_addr()?.port().to_string())?;
    fastrust::axum::serve(
        listener,
        api.into_router()
            .layer(TenantGuard::max_concurrency(1))
            .layer(Extension(thread::current().id())),
    )
    .await
}
