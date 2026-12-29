//! Time construction of a nested API, separately from HTTP throughput.
//! Run with cargo bench --locked -p fastrust-api --bench routers.
use std::{hint::black_box, time::Instant};

use fastrust::prelude::*;

#[derive(Deserialize, JsonSchema)]
struct Filter {
    archived: Option<bool>,
}

#[derive(Serialize, JsonSchema)]
struct Job {
    id: u32,
    archived: bool,
}

#[get("/jobs/{id}")]
async fn job(Path(id): Path<u32>, Query(filter): Query<Filter>) -> Json<Job> {
    Json(Job {
        id,
        archived: filter.archived.unwrap_or_default(),
    })
}

fn application() -> FastRust {
    let mut units = ApiRouter::new().tag("printing");
    for press in 0..20 {
        units = units.include_router(&format!("/press-{press}"), ApiRouter::new().route(job()));
    }
    let mut app = FastRust::new("Print shops", "1");
    for site in 0..30 {
        app = app.include_router(&format!("/site-{site}"), units.clone());
    }
    app
}

fn main() {
    let document = application().openapi();
    let paths = document["paths"].as_object().unwrap();
    assert_eq!(paths.len(), 600);
    assert!(paths["/site-29/press-19/jobs/{id}"]["get"]["responses"]["422"].is_object());
    drop(document);
    for docs in [false, true] {
        let build = || application().docs(docs).into_router();
        drop(black_box(build()));
        let mut samples = Vec::new();
        for _ in 0..21 {
            let start = Instant::now();
            let router = black_box(build());
            samples.push(start.elapsed());
            drop(router);
        }
        samples.sort_unstable();
        println!(
            "600 routes, docs={docs}: median {:?}, range {:?}..{:?}",
            samples[10], samples[0], samples[20]
        );
    }
}
