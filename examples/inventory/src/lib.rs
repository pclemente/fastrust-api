//! One stock lookup, exposed independently over HTTP and MCP.
use fastrust::{Mcp, prelude::*, rmcp};
use rmcp::{handler::server::wrapper::Parameters, tool, tool_router};

#[derive(Serialize, JsonSchema)]
struct Stock {
    available: u32,
}

fn lookup(item: &str) -> Stock {
    Stock {
        available: if item == "paper" { 5 } else { 0 },
    }
}

#[get("/stock/{item}", operation_id = "stock")]
pub async fn stock(Path(item): Path<String>) -> Json<Stock> {
    Json(lookup(&item))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Lookup {
    item: String,
}

pub struct Inventory;

#[tool_router]
impl Inventory {
    /// Check the number of units available at the print shop.
    #[tool]
    async fn get_stock(&self, Parameters(input): Parameters<Lookup>) -> rmcp::Json<Stock> {
        rmcp::Json(lookup(&input.item))
    }
}

pub fn tools() -> Mcp<Inventory> {
    Mcp::new(Inventory, Inventory::tool_router())
}
