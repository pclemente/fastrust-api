# Request and response models

For a JSON endpoint, start with one Rust struct that describes what the client can send. Derive `Deserialize` for parsing, `JsonSchema` for OpenAPI, and `Validate` for business rules. The `ValidatedJson` extractor runs those rules before your handler gets the value. Returning `ValidatedJson` runs them on the way out, too.

```rust
use fastrust::prelude::*;

#[derive(Deserialize, Serialize, JsonSchema, Validate)]
#[serde(deny_unknown_fields)]
struct Line {
    #[validate(length(min = 1, max = 80))]
    description: String,
    #[validate(range(min = 1, max = 100))]
    quantity: u16,
}

#[derive(Deserialize, JsonSchema, Validate)]
struct Order {
    #[validate(length(min = 1), nested)]
    lines: Vec<Line>,
}

#[post("/orders")]
async fn create_order(ValidatedJson(order): ValidatedJson<Order>) -> Json<usize> {
    Json(order.lines.len())
}
```

Send `{"lines":[{"description":"Tea","quantity":0}]}` with `Content-Type: application/json` and you get a 422 response:

```json
{"detail":[{"loc":["body","lines",0,"quantity"],"msg":"Input should be greater than or equal to 1","type":"greater_than_equal","ctx":{"ge":1}}]}
```

Length, range and common format annotations appear in the generated schema. Use `#[validate(nested)]` to run a child model's own rules. You can accept a root array directly with `ValidatedJson<Vec<Line>>`. Serde attributes handle tagged enums, renamed fields, default values and unknown keys. For a rule implemented in Rust code, add an explanation or example to the field's documentation; arbitrary code cannot be translated into JSON Schema.

| Input | Extractor | Notes |
| --- | --- | --- |
| JSON | `Json<T>` or `ValidatedJson<T>` | `Option<ValidatedJson<T>>` accepts an empty body or explicit JSON null. `Json<Option<T>>` requires the body but accepts null. |
| URL path | `Path<T>` or `ValidatedPath<T>` | One capture can be a scalar. Multiple captures can be a named struct or tuple in URL order. |
| Query | `Query<T>` or `ValidatedQuery<T>` | Use a struct. `?tag=tea&tag=coffee` maps to `Vec<String>`; add `#[serde(default)]` to allow none. |
| Form | `Form<T>` or `ValidatedForm<T>` | Reads the URL-encoded request **body** on every HTTP method. Enable `multipart` for multipart text. Repeated keys support list fields. Put the body extractor last. |
| Headers | `Header<T>` or `ValidatedHeader<T>` | The HTTP library passes lowercase names to Serde. Use `#[serde(rename = "x-request-id")]`. To show `X-Request-Id` in OpenAPI, use `#[serde(rename = "X-Request-Id", alias = "x-request-id")]`; clients can send either casing. |
| Cookies | `Cookie<T>` or `ValidatedCookie<T>` | Use cookie names as field names. Percent escapes in values are preserved. |

The plain forms deserialize and type-check. Use a `Validated*` extractor for a model with custom validator rules. A typed output DTO also makes it clear which fields can leave the process: return a `Json<PublicUser>` rather than returning a database row containing a password hash or private notes.

For a search such as `GET /labels?name=ink`, use `Query<T>`. If you're migrating a GET handler that explicitly declares a FastAPI `Form()`, keep `Form<T>` and send `name=ink` in the body with `Content-Type: application/x-www-form-urlencoded`. Some HTTP clients, including browser Fetch, do not support GET bodies; prefer query parameters for a new GET endpoint.

## A form with files

Enable the `multipart` feature. Define the text fields as an ordinary model and declare file names on the same type:

```rust
use fastrust::prelude::*;

#[derive(Deserialize, JsonSchema, Validate)]
struct Submission {
    #[validate(length(min = 1))]
    title: String,
}
impl MultipartModel for Submission {
    const FILES: &'static [FileField] = &[
        FileField::new("cover"),
        FileField::new("attachments").optional().repeated(),
    ];
}

#[post("/submissions")]
async fn submit(form: MultipartForm<Submission>) -> Json<usize> {
    Json(form.files("attachments").len())
}
```

The request body is `multipart/form-data`. An omitted `cover` produces a 422 at `["body","cover"]`; a repeated `attachments` preserves submission order. OpenAPI shows a binary field for the cover and a list of binary fields for the attachments. `form.fields` holds validated text data, and `form.file("cover")` returns the filename, declared content type and bytes. The filename and content type come from the client; they are not a storage path or verification of a format.

These extractors buffer declared uploads in memory, bounded by axum's request body limit (2 MiB by default); they do not spool large files to disk as Starlette does. The typed parser also limits a request to 1,000 text fields and 1,000 file fields. For larger uploads, set an explicit size limit and use [axum's streaming multipart extractor](../examples/transports/src/main.rs) to consume chunks. Files under undeclared names are ignored.

## Partial updates

A PATCH body needs to distinguish “leave the venue unchanged” from “clear the venue.” An `Option<String>` reads both an absent key and a JSON null as `None`. Use `PatchField` when those inputs have different meanings:

```rust
use fastrust::prelude::*;

#[derive(Deserialize, Serialize, JsonSchema)]
struct EventPatch {
    #[serde(default, skip_serializing_if = "PatchField::is_missing")]
    venue: PatchField<String>,
}

fn apply_update(stored: &mut Option<String>, patch: EventPatch) {
    patch.venue.apply(stored);
}
```

`{}` preserves the stored value; `{"venue":null}` clears it; `{"venue":"Hall A"}` replaces it. To validate an optional patch with a nested struct, derive `Validate` on that struct and mark the `PatchField<T>` field with `#[validate(nested)]`.

## Dates, IDs and URLs

Enable the `model-types` Cargo feature to use `fastrust::model_types::{Uuid, Url, DateTime, NaiveDate, NaiveTime, Utc}`. These are the underlying UUID, URL and Chrono types. Invalid text fails deserialization; the schema describes the corresponding wire format. A field typed as `DateTime<Utc>` accepts an RFC 3339 timestamp with an offset and serializes in UTC. For one integration only, add the crate and enable its Schemars feature in the application instead.

## Port a field that accepted flexible booleans or integers

If existing clients send `?enabled=YES` or a JSON field like `"limit":"10"`, enable the framework's `coerce` feature and annotate just those fields. The Rust types stay `bool` and `u32`; the same struct works in a `Query<T>`, a `Form<T>`, and a `Json<T>`.

```rust
use fastrust::prelude::*;

#[derive(Deserialize, Serialize, JsonSchema)]
struct Filters {
    #[serde(with = "coerce::Bool")]
    enabled: bool,
    #[serde(with = "coerce::Int::<u32>")]
    limit: u32,
}
```

`{"enabled":"YES","limit":"+1_0.00"}` becomes `{"enabled":true,"limit":10}` when serialized. Unannotated fields keep their usual Serde behavior. The adapters work on a field with a concrete boolean or integer type; they do not turn a missing or nullable field into a value. Field constraints still run in a `Validated*` extractor after parsing.

| Adapter | Accepted inputs | Rejections and boundaries |
| --- | --- | --- |
| `coerce::Bool` | JSON booleans; numeric 0/1 (including 0.0/1.0); strings `true/false`, `t/f`, `yes/no`, `y/n`, `on/off`, `1/0`, ignoring ASCII case. | No trimming: `" yes "`, `"1.0"`, null or 2 are invalid. |
| `coerce::Int::<T>` | Integers in the target range, JSON booleans as 0/1, integral floating-point tokens within the safe range, decimal strings with optional sign, surrounding whitespace, underscores between ASCII digits and an optional all-zero fractional suffix. | Rejects fractional values, exponents *in strings*, non-ASCII digits, hex, malformed underscores and overflow. `"1e2"` is invalid, but the JSON number `1e2` is accepted as 100. Supports i8/i16/i32/i64 and u8/u16/u32/u64. |

For large IDs, send an integer token or a decimal string. Floating-point tokens are converted only up to an absolute value of `2^53−1`. A float such as `9007199254740993.0` may already have rounded to a different ID before validation. FastRust rejects it even though Python can accept the rounded value. The optional feature enables serde_json's correctly rounded decimal parser. Repeated values for a scalar query field are rejected; use a vector when multiple values make sense.

OpenAPI publishes different input and output schemas. An input field has `anyOf` branches for strings and the supported native representations; the integer branch states its bounds. An output field is always a boolean or integer. The string pattern describes lexical syntax; checking the parsed integer's bounds and distinguishing a floating JSON token from an integer token happen at runtime. Pydantic's default schema typically advertises only the canonical field type. The [scalar oracle](../conformance/oracles/coercion.py) records the behavior of the pinned FastAPI/Pydantic application for 120 JSON and query examples.

## When porting a Pydantic model

* Serde's JSON types are strict: the string `"2"` does not deserialize as the number `2`. Test a migration against payloads your clients actually send.
* A structural parsing error stops deserialization at the first bad type or missing field. Once a model parses, its validator rules can report several failures at once. Parsing errors use wire field names; validator failures use Rust field names.
* For a body that FastAPI builds from multiple named parameters, define one envelope struct with the corresponding named fields. The JSON shape is the same and the HTTP body is only read once.
* Empty bodies, a JSON null, and whitespace are distinct. A required body that is absent gets `missing` at `["body"]`. Whitespace is malformed JSON. Syntax errors use `json_invalid` with an offset in characters from the beginning of the request; exact positions can differ between Serde and Python for malformed literals and strings. Syntax errors take precedence over an earlier type error in the same document.
* Numeric bounds and string length rules use familiar Pydantic error codes and include public bounds in `ctx`. Rejected values and parser-specific context are not echoed back.
* Malformed JSON and invalid model values receive 422 with different error codes. A wrong content type receives 415; an oversized body receives 413. An invalid `ValidatedJson<T>` **response** receives a generic JSON 500 without model contents. Starlette’s default 500 uses plain text.
* A limit on field length is applied after parsing. Bound the total body size separately with axum's `DefaultBodyLimit`.

The [reference app and fixtures](../conformance/oracles/inputs.py) reproduce request examples with FastAPI 0.167.0 and Pydantic 2.14.4. The Rust suite replays the recorded requests against the framework.
