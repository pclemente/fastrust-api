//! Build an HTTP service and its OpenAPI contract from the same Rust types.
//!
//! Register attributed handlers with [`FastRust::route`]. [`FastRust::into_router`]
//! returns an ordinary axum router: use Tower layers, supply dependencies with
//! [`axum::Extension`], or adapt the service for another HTTP runtime.

extern crate self as fastrust;

mod app;
mod background;
pub use background::BackgroundTasks;
mod base64_bytes;
pub use base64_bytes::Base64Bytes;
mod dependency;
#[cfg(feature = "docs-ui")]
mod docs_ui;
pub mod extra;
pub mod input;
mod openapi;
mod redirect;
pub use redirect::RedirectTo;
mod response;
pub mod security;
mod slash;
mod webhook;
pub use webhook::Webhook;
#[cfg(feature = "json-lines")]
pub mod stream;
#[cfg(feature = "json-lines")]
pub use stream::JsonLines;

#[cfg(feature = "mcp")]
pub use app::Mcp;
pub use app::{ApiRouter, FastRust, Route};
pub use axum;
pub use axum::http;
pub use fastrust_macros::*;
pub use input::*;
pub use openapi::{ApiInput, ApiOutput, Operation, OperationDoc, Schemas};
#[cfg(feature = "mcp")]
pub use rmcp;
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
    pub use crate::{
        ApiInput, ApiOutput, ApiRouter, FastRust, OperationDoc, RedirectTo, Schemas, Webhook,
    };
    pub use crate::{BackgroundTasks, Base64Bytes};
    pub use axum::Extension;
    pub use fastrust_macros::*;
    pub use schemars::JsonSchema;
    pub use serde::{Deserialize, Serialize};
    pub use validator::Validate;
}

/// Runtime support referenced by the endpoint macros.
#[doc(hidden)]
pub mod __private {
    pub use crate::response::{finish_response, run_sync};
}
