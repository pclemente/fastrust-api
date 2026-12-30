---
description: Map Pydantic field rules to Rust types. Validate JSON, forms and partial updates and decide when to accept a number written as a string.
---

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

`POST /orders` with `Content-Type: application/json` and `{"lines":[{"description":"Tea","quantity":0}]}` returns 422. The location identifies the first line's quantity.

```json
{"detail":[{"loc":["body","lines",0,"quantity"],"msg":"Input should be greater than or equal to 1","type":"greater_than_equal","ctx":{"ge":1}}]}
```

Length, range and common format annotations appear in the generated schema. Use `#[validate(nested)]` to run a child model's own rules. You can accept a root array directly with `ValidatedJson<Vec<Line>>`. Serde attributes handle tagged enums, renamed fields, default values and unknown keys. Explain any custom rules in the field's documentation so clients can see constraints that JSON Schema cannot express.

| Input | Extractor | Notes |
| --- | --- | --- |
| JSON | `Json<T>` or `ValidatedJson<T>` | `Option<ValidatedJson<T>>` accepts an empty body or explicit JSON null. `Json<Option<T>>` requires the body but accepts null. |
| URL path | `Path<T>` or `ValidatedPath<T>` | One capture can be a scalar. Multiple captures can be a named struct or tuple in URL order. |
| Query | `Query<T>` or `ValidatedQuery<T>` | Use a struct. `?tag=tea&tag=coffee` maps to `Vec<String>`. Add `#[serde(default)]` to allow none. |
| Form | `Form<T>` or `ValidatedForm<T>` | Reads the URL-encoded request **body** on every HTTP method. Enable `multipart` for multipart text. Repeated keys support list fields. Put the body extractor last. |
| Headers | `Header<T>` or `ValidatedHeader<T>` | The HTTP library passes lowercase names to Serde. Use `#[serde(rename = "x-request-id")]`. To show `X-Request-Id` in OpenAPI, use `#[serde(rename = "X-Request-Id", alias = "x-request-id")]`. Clients can send either casing. |
| Cookies | `Cookie<T>` or `ValidatedCookie<T>` | Use cookie names as field names. Percent escapes in values are preserved. |

Plain extractors deserialize and type-check. Use a `Validated*` extractor to run custom rules. Return a public type such as `Json<PublicUser>` to keep password hashes and private notes out of responses.

For a search such as `GET /labels?name=ink`, use `Query<T>`. If you're migrating a GET handler that explicitly declares a FastAPI `Form()`, keep `Form<T>` and send `name=ink` in the body with `Content-Type: application/x-www-form-urlencoded`. Some HTTP clients, including browser Fetch, do not support GET bodies.

### Preserve repeated values

Send `GET /v1/presses/7?tags=ink&tags=&tags=ink` with `x-trace: front-desk`
and no body to the [comparison servers](../conformance/README.md). Both
return 200 with the following JSON.

```json
{"id":7,"limit":20,"tags":["ink","","ink"],"trace":"front-desk","theme":null}
```

The middle entry is an empty string. Leave out all three keys and you
get an empty list instead. The [FastAPI handler](../conformance/reference.py)
uses a Python list alias, supported for repeated inputs in
[FastAPI 0.170.5](https://github.com/fastapi/fastapi/pull/17070).
The [Rust handler](../conformance/src/main.rs) uses `type Tags = Vec<String>;`
and `#[serde(default)]`. Both expose an optional array of strings in OpenAPI.

## A form with files

Enable the `multipart` feature. Define the text fields as an ordinary model and declare file names on the same type.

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

The request body is `multipart/form-data`. An omitted `cover` produces a 422 at `["body","cover"]`. Repeated `attachments` preserve submission order. OpenAPI shows a binary field for the cover and a list of binary fields for the attachments. `form.fields` holds validated text data, and `form.file("cover")` returns the filename, declared content type and bytes. Choose a storage path on the server and verify the file format independently of the client's metadata.

These extractors buffer declared uploads in memory, bounded by axum's request body limit (2 MiB by default). If your Starlette application relies on spooling large files to disk, set an explicit size limit and use [axum's streaming multipart extractor](../examples/transports/src/main.rs) to consume chunks. The typed parser limits a request to 1,000 text fields and 1,000 file fields. Files under undeclared names are ignored.

## Partial updates

A PATCH body needs to distinguish “leave the venue unchanged” from “clear the venue.” An `Option<String>` reads both an absent key and a JSON null as `None`. Use `PatchField` when those inputs have different meanings.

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

`{}` preserves the stored value. `{"venue":null}` clears it and `{"venue":"Hall A"}` replaces it. To validate an optional patch with a nested struct, derive `Validate` on that struct and mark the `PatchField<T>` field with `#[validate(nested)]`.

## Dates, IDs and URLs

Enable `model-types` to import UUID, URL and Chrono types from `fastrust::model_types`. Choose the time type according to what a client sends.

| Rust type | Example input | Meaning |
| --- | --- | --- |
| `NaiveDate` or `NaiveTime` | `2024-01-01` or `10:11:12` | A date or a time on its own. |
| `NaiveDateTime` | `2024-01-01T10:11:12` | Local date and time without an offset. OpenAPI uses `partial-date-time`. |
| `DateTime<Utc>` | `2024-01-01T10:11:12+01:00` | An instant with an offset. The response uses UTC. |

Use `Uuid` for an identifier and `Url` for a URL. Invalid text produces a 422. For a path with a single capture such as `/sheets/{finish}`, an unknown enum variant also points to the capture, `["path","finish"]`. With several captures, a parser error that identifies no particular field can only report `["path"]`.

## Accept a count or a label

In the [comparison app](../conformance/src/main.rs), clients can request a count or use a label such as `all`. FastAPI 0.170.5 reads an individual `copies: int | str` query parameter in string mode. Supplying `?copies=1` selects the integer. Omitting it preserves the string default `"1"`.

Use an untagged enum to make that choice explicit. Enable `model-types` and `coerce`. The app mounts this route under `/v1`.

```rust
use fastrust::{model_types::NaiveDateTime, prelude::*};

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
```

| Request | Status | JSON response or error location |
| --- | --- | --- |
| `GET /v1/schedule/2024-01-01T10:11:12?copies=1` | 200 | `["2024-01-01T10:11:12",1]` |
| `GET /v1/schedule/2024-01-01T10:11:12?copies=all` | 200 | `["2024-01-01T10:11:12","all"]` |
| `GET /v1/schedule/2024-01-01T10:11:12` | 200 | `["2024-01-01T10:11:12","1"]` |
| `GET /v1/schedule/2024-01-01` | 422 | `["path","when"]` |

Serde tries variants in declaration order. Here `Label` accepts any remaining string, including numbers outside the `u32` range. Python integers have no such bound. If only `all` is valid, restrict the label to that value.

The [FastAPI handler](../conformance/reference.py) uses `Path(strict=True)` for the datetime. Both handlers reject a date on its own. FastAPI also accepts timestamps with an offset. This Rust route expects local time, so use `DateTime<Utc>` for clients sending an offset.

OpenAPI lists `copies` as an optional integer or string with default `"1"`. This conversion applies only to fields that opt in. The [parameter tests](../crates/fastrust/tests/string_parameters.rs) show a UUID with a text fallback, numeric header, cookie and form values, and repeated `?sheet=1&sheet=2` values that stay strings.

## Port a field that accepted flexible booleans or integers

If existing clients send `?enabled=YES` or a JSON field like `"limit":"10"`, enable the framework's `coerce` feature and annotate just those fields. The Rust types stay `bool` and `u32`. The same struct works in a `Query<T>`, a `Form<T>`, and a `Json<T>`.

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

`{"enabled":"YES","limit":"+1_0.00"}` becomes `{"enabled":true,"limit":10}` when serialized. Unannotated fields keep their usual Serde behavior. The adapters require a concrete boolean or integer field. Handle missing values separately. A `Validated*` extractor still checks constraints after parsing.

| Adapter | Accepted inputs | Rejections and boundaries |
| --- | --- | --- |
| `coerce::Bool` | JSON booleans, numeric 0/1 (including 0.0/1.0) and strings `true/false`, `t/f`, `yes/no`, `y/n`, `on/off`, `1/0`, ignoring ASCII case. | Whitespace matters. `" yes "`, `"1.0"`, null and 2 are invalid. |
| `coerce::Int::<T>` | Integers in the target range, JSON booleans as 0/1, integral floating-point tokens within the safe range, decimal strings with optional sign, surrounding whitespace, underscores between ASCII digits and an optional all-zero fractional suffix. | Rejects fractional values, exponents *in strings*, non-ASCII digits, hex, malformed underscores and overflow. `"1e2"` is invalid, but the JSON number `1e2` is accepted as 100. Supports i8/i16/i32/i64 and u8/u16/u32/u64. |

For large IDs, send an integer token or a decimal string. Floating-point tokens are converted only up to an absolute value of `2^53−1`. A float such as `9007199254740993.0` may already have rounded to a different ID before validation. FastRust rejects it even though Python can accept the rounded value. The optional feature enables serde_json's correctly rounded decimal parser. Repeated values for a scalar query field are rejected. Use a vector when multiple values make sense.

For these two fields the OpenAPI input schema lists strings and supported native representations under `anyOf`. The integer branch states its bounds. The parser also checks those bounds for numeric strings at runtime. The output schema shows the canonical boolean or integer type. Pydantic typically shows only that canonical type for inputs too. The [comparison script](../conformance/oracles/coercion.py) records 120 JSON and query examples.

## When porting a Pydantic model

* By default, a JSON string such as `"2"` fails validation on an integer field. Test a migration against payloads your clients actually send.
* A structural parsing error stops deserialization at the first bad type or missing field. Once a model parses, its validator rules can report several failures at once. Parsing errors use wire field names. Validator failures use Rust field names.
* For a body that FastAPI builds from multiple named parameters, define one envelope struct with the corresponding named fields. The JSON shape is the same and the HTTP body is only read once.
* Empty bodies, a JSON null, and whitespace are distinct. A required body that is absent gets `missing` at `["body"]`. Whitespace is malformed JSON. Syntax errors use `json_invalid` with an offset in characters from the beginning of the body. Exact positions can differ between Serde and Python for malformed literals and strings. Syntax errors take precedence over an earlier type error in the same document.
* Numeric bounds and string length rules use familiar Pydantic error codes and include public bounds in `ctx`. Rejected values and parser-specific context are not echoed back.
* Malformed JSON and invalid model values receive 422 with different error codes. A wrong content type receives 415. An oversized body receives 413. An invalid `ValidatedJson<T>` **response** receives a generic JSON 500 without model contents. Starlette’s default 500 uses plain text.
* A limit on field length is applied after parsing. Bound the total body size separately with axum's `DefaultBodyLimit`.

The [comparison suite](../conformance/README.md) sends the schedule requests to both servers. The [input fixtures](../conformance/oracles/inputs.py) record additional cases against the [pinned FastAPI and Pydantic versions](../conformance/requirements.txt) for the Rust tests to replay.
