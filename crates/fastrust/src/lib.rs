//! Build an HTTP service and its OpenAPI contract from the same Rust types.
//!
//! Register attributed handlers with [`FastRust::route`]. [`FastRust::into_router`]
//! returns an ordinary axum router: use Tower layers, supply dependencies with
//! [`axum::Extension`], or adapt the service for another HTTP runtime.

extern crate self as fastrust;

mod app;
#[cfg(feature = "docs-ui")]
mod docs_ui;
pub mod extra;
pub mod input;
mod openapi;
pub mod security;
mod slash;
#[cfg(feature = "json-lines")]
pub mod stream;
#[cfg(feature = "json-lines")]
pub use stream::JsonLines;

pub use app::{ApiRouter, FastRust, Route};
pub use axum;
pub use axum::http;
pub use fastrust_macros::*;
pub use input::*;
pub use openapi::{ApiInput, ApiOutput, Operation, OperationDoc, Schemas};
pub use schemars;
pub use security::*;
pub use serde;
pub use serde_json;
pub use validator;

pub mod prelude {
    //! Common imports for an API module.
    pub use crate::input::*;
    pub use crate::security::*;
    #[cfg(feature = "json-lines")]
    pub use crate::stream::JsonLines;
    pub use crate::{ApiInput, ApiOutput, ApiRouter, FastRust, OperationDoc, Schemas};
    pub use axum::Extension;
    pub use fastrust_macros::*;
    pub use schemars::JsonSchema;
    pub use serde::{Deserialize, Serialize};
    pub use validator::Validate;
}
