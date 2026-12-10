//! Outgoing HTTP contracts: a named OpenAPI webhook or an operation callback.
use std::collections::BTreeMap;

use http::Method;
use schemars::JsonSchema;
use serde_json::{Map, Value, json};

use crate::Schemas;

type Model = fn(&mut Schemas) -> Value;

/// Describe an outbound JSON notification. Register it with
/// [`FastRust::webhook`](crate::FastRust::webhook) or attach it to an operation
/// with [`Route::callback`](crate::Route::callback). It does not send a request.
#[derive(Clone)]
pub struct Webhook {
    pub(crate) name: String,
    method: Method,
    request: Model,
    summary: Option<String>,
    responses: BTreeMap<u16, (String, Option<Model>)>,
}

impl Webhook {
    /// Describe the model *serialized by your service* and sent to the receiver.
    pub fn post<T: JsonSchema>(name: impl Into<String>) -> Self {
        let name = name.into();
        assert!(!name.is_empty(), "webhook name must not be empty");
        Self {
            name,
            method: Method::POST,
            request: Schemas::output::<T>,
            summary: None,
            responses: BTreeMap::new(),
        }
    }

    pub fn method(mut self, method: Method) -> Self {
        assert!(
            matches!(
                method,
                Method::POST
                    | Method::PUT
                    | Method::PATCH
                    | Method::DELETE
                    | Method::GET
                    | Method::HEAD
                    | Method::OPTIONS
                    | Method::TRACE
            ),
            "unsupported OpenAPI operation method"
        );
        self.method = method;
        self
    }

    pub fn summary(mut self, summary: impl Into<String>) -> Self {
        self.summary = Some(summary.into());
        self
    }

    /// Document a receiver response with no body.
    pub fn response(mut self, status: u16, description: impl Into<String>) -> Self {
        assert!(
            (100..=599).contains(&status),
            "invalid response status {status}"
        );
        self.responses.insert(status, (description.into(), None));
        self
    }

    /// Document JSON returned by the receiver and *deserialized by your service*.
    pub fn json_response<T: JsonSchema>(
        mut self,
        status: u16,
        description: impl Into<String>,
    ) -> Self {
        assert!(
            (200..=599).contains(&status) && !matches!(status, 204 | 205 | 304),
            "status {status} cannot carry this JSON response"
        );
        self.responses
            .insert(status, (description.into(), Some(Schemas::input::<T>)));
        self
    }

    pub(crate) fn insert(&self, path_item: &mut Value, schemas: &mut Schemas) {
        let method = self.method.as_str().to_ascii_lowercase();
        assert!(
            path_item.get(&method).is_none(),
            "duplicate {} operation for webhook '{}'",
            self.method,
            self.name
        );
        let mut responses = Map::new();
        for (status, (description, model)) in &self.responses {
            let mut response = json!({"description": description});
            if let Some(model) = model {
                response["content"] = json!({"application/json":{"schema":model(schemas)}});
            }
            responses.insert(status.to_string(), response);
        }
        if responses.is_empty() {
            responses.insert("200".into(), json!({"description":"Webhook accepted"}));
        }
        let mut op = json!({
            "requestBody":{"required":true, "content":{"application/json":{"schema":(self.request)(schemas)}}},
            "responses": responses
        });
        if let Some(summary) = &self.summary {
            op["summary"] = json!(summary);
        }
        path_item[method] = op;
    }
}
