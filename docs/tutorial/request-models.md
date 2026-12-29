---
description: Build a quote endpoint with a print ID in the path, a rush option in the query and a validated number of copies in the JSON body.
---

# Model a request

A quote needs three inputs: which print the customer wants, how many copies to
produce, and whether to rush delivery. Put the print ID in the path, the
optional delivery policy in the query string, and the order in a JSON body.

The remaining tutorial uses a complete print-shop project. Stop the hello server
with Ctrl+C first; both services use port 8000. If you started with an empty
project, open a separate terminal and get the examples:

```sh
git clone --branch v0.4.0 https://github.com/pclemente/fastrust-api
cd fastrust-api
```

From the framework checkout, run:

```sh
cargo run -p fastrust-guide --bin print-shop
```

## Define what crosses the wire

<!-- source: examples/guide/src/lib.rs#models -->
```rust
#[derive(Deserialize, JsonSchema, Validate)]
#[serde(deny_unknown_fields)]
struct PrintRequest {
    /// Number of copies in this run.
    #[validate(range(min = 1, max = 100))]
    copies: u32,
}

#[derive(Deserialize, JsonSchema)]
struct Delivery {
    #[serde(default)]
    rush: bool,
}

#[derive(Serialize, JsonSchema)]
struct Price {
    print_id: u64,
    total_cents: u32,
}

#[derive(Serialize, JsonSchema)]
struct UnknownPrint {
    print_id: u64,
}
```

`PrintRequest` accepts 1–100 copies. Unknown body fields are rejected because
this particular model opts into `deny_unknown_fields`. Omitting `rush` gives
`false` because of the Serde default. The `Price` model controls which fields
can leave the handler. Nothing requires a database model and a public model
to have the same shape.

## Use the models in the handler

<!-- source: examples/guide/src/lib.rs#quote -->
```rust
/// Price a print order.
///
/// Rush delivery adds a flat 200 cents per order. All prices are in euros.
#[post("/prints/{id}/quote", tags = ["prices"], responses = [(404, HttpError<UnknownPrint>)])]
async fn quote(
    Path(id): Path<u64>,
    Query(delivery): Query<Delivery>,
    ValidatedJson(order): ValidatedJson<PrintRequest>,
) -> Result<Json<Price>, HttpError<UnknownPrint>> {
    let unit_cents = match id {
        1 => 450,
        2 => 700,
        _ => {
            return Err(HttpError::with_detail(
                StatusCode::NOT_FOUND,
                UnknownPrint { print_id: id },
            ));
        }
    };
    let shipping = if delivery.rush { 200 } else { 0 };
    Ok(Json(Price {
        print_id: id,
        total_cents: order.copies * unit_cents + shipping,
    }))
}
```

Extractors that consume the body come last. The JSON decoder produces a
`PrintRequest`; `ValidatedJson` runs its field rules before the function runs.
To use the derives in another project, add `validator@0.20` with feature `derive`.

```sh
curl -i 'http://127.0.0.1:8000/prints/1/quote?rush=true' \
  -H 'Content-Type: application/json' -d '{"copies":2}'
```

Two copies cost 900 cents and rush delivery adds 200. Expect HTTP 200 and
`{"print_id":1,"total_cents":1100}`. Remove the query string and the total is
900. Try both in Swagger UI, then send zero copies.

Continue to [Return useful errors](responses.md).
