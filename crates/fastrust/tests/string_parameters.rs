use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
};
use fastrust::prelude::*;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn send(app: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 8192).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn get(path: &str) -> Request<Body> {
    Request::get(path).body(Body::empty()).unwrap()
}

#[derive(Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
enum Finish {
    Matte,
    Gloss,
}

#[get("/sheets/{finish}")]
async fn sheets(Path(finish): Path<Finish>) -> Json<Finish> {
    Json(finish)
}

#[tokio::test]
async fn unknown_enum_reports_the_single_capture_without_echoing_its_value() {
    #[get("/presses/{id}/sheets/{finish}")]
    async fn press_sheets(Path(pair): Path<(u32, Finish)>) -> Json<Finish> {
        Json(pair.1)
    }

    let api = FastRust::new("Print", "1")
        .route(sheets())
        .route(press_sheets());
    let operation = &api.openapi()["paths"]["/sheets/{finish}"]["get"];
    assert_eq!(operation["parameters"][0]["name"], "finish");
    assert!(operation["responses"]["422"].is_object());
    let app = api.into_router();
    assert_eq!(
        send(&app, get("/sheets/matte")).await,
        (StatusCode::OK, json!("matte"))
    );
    let (status, error) = send(&app, get("/sheets/private-value")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["detail"][0]["loc"], json!(["path", "finish"]));
    assert!(!error.to_string().contains("private-value"));

    // axum does not give a tuple position for unknown enum variants.
    let (status, error) = send(&app, get("/presses/1/sheets/unknown")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["detail"][0]["loc"], json!(["path"]));
}

#[cfg(feature = "model-types")]
#[tokio::test]
async fn local_datetime_requires_a_time_and_has_no_offset() {
    use fastrust::model_types::NaiveDateTime;

    #[get("/schedule/{when}")]
    async fn schedule(Path(when): Path<NaiveDateTime>) -> Json<NaiveDateTime> {
        Json(when)
    }

    let api = FastRust::new("Print", "1").route(schedule());
    let parameter = &api.openapi()["paths"]["/schedule/{when}"]["get"]["parameters"][0];
    assert_eq!(parameter["schema"]["format"], "partial-date-time");
    let app = api.into_router();
    assert_eq!(
        send(&app, get("/schedule/2024-01-01T10:11:12")).await,
        (StatusCode::OK, json!("2024-01-01T10:11:12"))
    );
    for path in ["/schedule/2024-01-01", "/schedule/2024-01-01T10:11:12Z"] {
        let (status, error) = send(&app, get(path)).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{path}");
        assert_eq!(error["detail"][0]["loc"], json!(["path", "when"]));
    }
}

#[cfg(all(feature = "model-types", feature = "coerce"))]
#[tokio::test]
async fn typed_variants_can_precede_text_without_coercing_repeated_query_values() {
    use fastrust::model_types::Uuid;

    #[derive(Deserialize, Serialize, JsonSchema)]
    #[serde(untagged)]
    enum Reference {
        Id(Uuid),
        Name(String),
    }

    #[derive(Deserialize, Serialize, JsonSchema)]
    #[serde(untagged)]
    enum Copies {
        Number(#[serde(deserialize_with = "coerce::Int::<u32>::deserialize")] u32),
        Label(String),
    }

    #[derive(Deserialize, JsonSchema)]
    struct Selection {
        copies: Copies,
    }

    #[derive(Deserialize, JsonSchema)]
    struct Sheets {
        sheet: Vec<String>,
    }

    #[post("/proofs/{key}")]
    async fn proof(
        Path(key): Path<Reference>,
        Query(sheets): Query<Sheets>,
        Header(header): Header<Selection>,
        Cookie(cookie): Cookie<Selection>,
        Form(form): Form<Selection>,
    ) -> Json<(Reference, Vec<String>, Copies, Copies, Copies)> {
        Json((key, sheets.sheet, header.copies, cookie.copies, form.copies))
    }

    let api = FastRust::new("Print", "1").route(proof());
    let schema = &api.openapi()["components"]["schemas"]["Input.Copies"]["anyOf"];
    assert_eq!(schema[0]["type"], "integer");
    assert_eq!(schema[1]["type"], "string");
    let app = api.into_router();
    let request = |key: &str, copies: &str| {
        Request::post(format!("/proofs/{key}?sheet=1&sheet=2"))
            .header("copies", "3")
            .header("cookie", "copies=4")
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from(format!("copies={copies}")))
            .unwrap()
    };
    let id = "11111111111111111111111111111111";
    assert_eq!(
        send(&app, request(id, "5")).await,
        (
            StatusCode::OK,
            json!(["11111111-1111-1111-1111-111111111111", ["1", "2"], 3, 4, 5])
        )
    );
    assert_eq!(
        send(&app, request("latest", "all")).await,
        (StatusCode::OK, json!(["latest", ["1", "2"], 3, 4, "all"]))
    );
    let (status, error) = send(&app, request("latest", "1&copies=2")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(error["detail"][0]["loc"], json!(["body", "copies"]));
}
