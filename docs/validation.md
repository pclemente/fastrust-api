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
{"detail":[{"loc":["body","lines",0,"quantity"],"msg":"Value must be between 1 and 100","type":"range"}]}
```

Length, range and common format annotations appear in the generated schema. Use `#[validate(nested)]` to run a child model's own rules. You can accept a root array directly with `ValidatedJson<Vec<Line>>`. Serde attributes handle tagged enums, renamed fields, default values and unknown keys. For a rule implemented in Rust code, add an explanation or example to the field's documentation; arbitrary code cannot be translated into JSON Schema.

| Input | Extractor | Notes |
| --- | --- | --- |
| JSON | `Json<T>` or `ValidatedJson<T>` | Use `Option<ValidatedJson<T>>` for an optional JSON body. |
| URL path | `Path<T>` or `ValidatedPath<T>` | One capture can be a scalar. Multiple captures can be a named struct or tuple in URL order. |
| Query | `Query<T>` or `ValidatedQuery<T>` | Use a struct. `?tag=tea&tag=coffee` maps to `Vec<String>`; add `#[serde(default)]` to allow none. |
| URL-encoded form | `Form<T>` or `ValidatedForm<T>` | Supports repeated keys. Put request-body extractors last in the handler signature. |
| Headers | `Header<T>` or `ValidatedHeader<T>` | Name fields for lowercase HTTP headers: `#[serde(rename = "x-request-id")]`. |
| Cookies | `Cookie<T>` or `ValidatedCookie<T>` | Use cookie names as field names. Percent escapes in values are preserved. |

The plain forms deserialize and type-check. Use a `Validated*` extractor for a model with custom validator rules. A typed output DTO also makes it clear which fields can leave the process: return a `Json<PublicUser>` rather than returning a database row containing a password hash or private notes.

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

## When porting a Pydantic model

* Serde's JSON types are strict: the string `"2"` does not deserialize as the number `2`. Test a migration against payloads your clients actually send.
* A structural parsing error stops deserialization at the first bad type or missing field. Once a model parses, its validator rules can report several failures at once. Parsing errors use wire field names; validator failures use Rust field names.
* For a body that FastAPI builds from multiple named parameters, define one envelope struct with the corresponding named fields. The JSON shape is the same and the HTTP body is only read once.
* Malformed JSON and invalid model values receive 422 with different error codes. A wrong content type receives 415; an oversized body receives 413. An invalid `ValidatedJson<T>` **response** receives a generic 500 without model contents.
* A limit on field length is applied after parsing. Bound the total body size separately with axum's `DefaultBodyLimit`.
