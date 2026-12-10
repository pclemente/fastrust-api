use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use axum::{
    Router,
    extract::FromRequestParts,
    http::{Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{MethodRouter, get},
};
use bytes::Bytes;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::openapi::DescribeOutput;
use crate::{ApiInput, ApiOutput, Operation, OperationDoc, RequestError, Schemas, Webhook};

/// One request-parts extractor supplies both the runtime guard and its metadata.
/// These function pointers are created at registration; there is no registry
/// lookup on the request path.
#[derive(Clone, Copy)]
struct Dependency {
    background_tasks: bool,
    wrap: fn(MethodRouter) -> MethodRouter,
    describe: fn(&str, &mut OperationDoc, &mut Schemas),
}

impl Dependency {
    fn of<T: FromRequestParts<()> + ApiInput + 'static>() -> Self {
        Self {
            background_tasks: T::USES_BACKGROUND_TASKS,
            wrap: |router| router.route_layer(axum::middleware::from_extractor::<T>()),
            describe: T::describe_input,
        }
    }
}

/// One runtime route paired with its documentation. Normally created by an
/// endpoint attribute such as `#[get("/items")]`.
#[derive(Clone)]
pub struct Route {
    dependencies: Vec<Dependency>,
    transforms: Vec<RouteTransform>,
    method: Method,
    include_in_schema: bool,
    path: String,
    handler: MethodRouter,
    operation: Operation,
}

impl Route {
    pub fn new(method: Method, path: &str, handler: MethodRouter, operation: Operation) -> Self {
        assert!(path.starts_with('/'), "route paths must start with '/'");
        Self {
            transforms: Vec::new(),
            dependencies: Vec::new(),
            include_in_schema: true,
            method,
            path: path.into(),
            handler,
            operation,
        }
    }
    /// Run a request-parts extractor before the handler and document its
    /// parameters, security, and rejections. Its return value is discarded.
    /// Use `Depends<T>` as the extractor to share a cached value with handlers.
    pub fn dependency<T: FromRequestParts<()> + ApiInput + 'static>(mut self) -> Self {
        self.dependencies.push(Dependency::of::<T>());
        self
    }

    /// Keep an endpoint routable while optionally omitting it from OpenAPI.
    pub fn include_in_schema(mut self, include: bool) -> Self {
        self.include_in_schema = include;
        self
    }

    /// Document an outbound callback for this operation. The expression selects
    /// the receiver URL, e.g. `"{$request.body#/callback_url}"`. This describes
    /// the exchange only; the application implements delivery.
    pub fn callback(self, expression: impl Into<String>, event: Webhook) -> Self {
        let expression = expression.into();
        self.document(move |operation, schemas| {
            event.insert(
                &mut operation["callbacks"][&event.name][&expression],
                schemas,
            );
        })
    }

    /// Decorate this operation before it enters the shared document. The registry
    /// can describe callback payloads with `schemas.output::<T>()` or register
    /// request types with `schemas.input::<T>()`. Does not affect routing.
    pub fn document(
        mut self,
        transform: impl Fn(&mut Value, &mut Schemas) + Send + Sync + 'static,
    ) -> Self {
        self.transforms.push(Arc::new(transform));
        self
    }
}

/// A reusable set of operations mounted under one prefix.
#[derive(Default, Clone)]
pub struct ApiRouter {
    hidden: bool,
    deprecated: bool,
    responses: Vec<(u16, DescribeOutput)>,
    dependencies: Vec<Dependency>,
    routes: Vec<Route>,
    tags: Vec<String>,
}

impl ApiRouter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Hide the whole group from OpenAPI while keeping its routes available.
    pub fn include_in_schema(mut self, include: bool) -> Self {
        self.hidden = !include;
        self
    }

    /// Mark every visible operation in this group and nested groups deprecated.
    pub fn deprecated(mut self, deprecated: bool) -> Self {
        self.deprecated = deprecated;
        self
    }

    /// Document a shared response (for example an error returned by a guard).
    /// Endpoints and more deeply nested routers override the same status code.
    pub fn response<T: ApiOutput>(mut self, status: u16) -> Self {
        assert!(
            (100..=599).contains(&status),
            "invalid response status {status}"
        );
        if let Some(previous) = self.responses.iter_mut().find(|(s, _)| *s == status) {
            previous.1 = T::describe_output;
        } else {
            self.responses.push((status, T::describe_output));
        }
        self
    }

    /// Run a request-parts extractor before the handler and document its
    /// parameters, security, and rejections. Its return value is discarded.
    /// Use `Depends<T>` as the extractor to share a cached value with handlers.
    pub fn dependency<T: FromRequestParts<()> + ApiInput + 'static>(mut self) -> Self {
        self.dependencies.push(Dependency::of::<T>());
        self
    }

    pub fn route(mut self, route: Route) -> Self {
        self.routes.push(route);
        self
    }

    /// Apply an OpenAPI tag to all operations in this group.
    pub fn tag(mut self, tag: impl Into<String>) -> Self {
        self.tags.push(tag.into());
        self
    }

    pub fn include_router(mut self, prefix: &str, group: ApiRouter) -> Self {
        self.routes.extend(group.mounted(prefix));
        self
    }

    fn mounted(self, prefix: &str) -> impl Iterator<Item = Route> + '_ {
        assert!(
            prefix.is_empty() || prefix.starts_with('/'),
            "route prefixes must start with '/'"
        );
        let prefix = prefix.trim_end_matches('/');
        self.routes.into_iter().map(move |mut route| {
            route.path = format!("{prefix}{}", route.path);
            route.include_in_schema &= !self.hidden;
            if self.deprecated {
                route.operation.deprecated(true);
            }
            route.operation.inherit_responses(&self.responses);
            route
                .dependencies
                .splice(0..0, self.dependencies.iter().copied());
            for tag in &self.tags {
                route.operation.tag(tag);
            }
            route
        })
    }
}

type RouteTransform = Arc<dyn Fn(&mut Value, &mut Schemas) + Send + Sync>;
type Transform = Arc<dyn Fn(&mut Value) + Send + Sync>;

#[derive(Clone)]
struct ValidationFormatter {
    response: Arc<dyn Fn(&RequestError) -> Response + Send + Sync>,
    schema: fn(&mut Schemas) -> Value,
}

/// Application metadata, handlers and documentation.
#[derive(Clone)]
pub struct FastRust {
    webhooks: Vec<Webhook>,
    dependencies: Vec<Dependency>,
    title: String,
    version: String,
    description: Option<String>,
    routes: Vec<Route>,
    servers: Vec<String>,
    transforms: Vec<Transform>,
    docs: bool,
    redirect_slashes: bool,
    validation_formatter: Option<ValidationFormatter>,
    swagger_parameters: Map<String, Value>,
    openapi_url: Option<String>,
    docs_url: Option<String>,
    redoc_url: Option<String>,
}

impl FastRust {
    pub fn new(title: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            dependencies: Vec::new(),
            title: title.into(),
            webhooks: Vec::new(),
            version: version.into(),
            description: None,
            routes: Vec::new(),
            servers: Vec::new(),
            transforms: Vec::new(),
            docs: true,
            redirect_slashes: true,
            validation_formatter: None,
            swagger_parameters: Map::new(),
            openapi_url: Some("/openapi.json".into()),
            docs_url: Some("/docs".into()),
            redoc_url: Some("/redoc".into()),
        }
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Add a named outbound webhook to the OpenAPI document. No inbound route
    /// is registered. The receiver response defaults to 200 if none is specified.
    pub fn webhook(mut self, event: Webhook) -> Self {
        self.webhooks.push(event);
        self
    }

    /// Add a server URL (or a proxy mount such as `"/api/v1"`) to the contract.
    pub fn server(mut self, url: impl Into<String>) -> Self {
        self.servers.push(url.into());
        self
    }

    /// Run a request-parts extractor before the handler and document its
    /// parameters, security, and rejections. Its return value is discarded.
    /// Use `Depends<T>` as the extractor to share a cached value with handlers.
    pub fn dependency<T: FromRequestParts<()> + ApiInput + 'static>(mut self) -> Self {
        self.dependencies.push(Dependency::of::<T>());
        self
    }

    pub fn route(mut self, route: Route) -> Self {
        self.routes.push(route);
        self
    }

    pub fn include_router(mut self, prefix: &str, router: ApiRouter) -> Self {
        self.routes.extend(router.mounted(prefix));
        self
    }

    /// Disable or enable all documentation HTTP routes, including the schema.
    /// Building or exporting the schema explicitly with [`Self::openapi`] still works.
    pub fn docs(mut self, enabled: bool) -> Self {
        self.docs = enabled;
        self
    }

    /// Issue a 307 when a request only differs from a known route by its trailing
    /// slash. Exact routes take precedence. Disable this to provide your own
    /// fallback when combining independent routers.
    pub fn redirect_slashes(mut self, enabled: bool) -> Self {
        self.redirect_slashes = enabled;
        self
    }

    /// Replace structured request-validation failures with your JSON type.
    /// The generated 422 response schema follows the formatter's return type.
    /// Application-generated 422 responses and transport errors keep their own
    /// behavior; handlers may explicitly document additional response variants.
    pub fn on_validation_error<T>(
        mut self,
        format: impl Fn(&RequestError) -> T + Send + Sync + 'static,
    ) -> Self
    where
        T: Serialize + JsonSchema,
    {
        self.validation_formatter = Some(ValidationFormatter {
            schema: Schemas::output::<T>,
            response: Arc::new(move |error| {
                let mut response = axum::Json(format(error)).into_response();
                if response.status().is_success() {
                    *response.status_mut() = StatusCode::UNPROCESSABLE_ENTITY;
                }
                response
            }),
        });
        self
    }

    /// Merge JSON options for the embedded Swagger UI (for example
    /// `{"docExpansion":"none","displayRequestDuration":true}`). FastRust owns
    /// the schema and mount paths, external validator policy, and DOM element.
    pub fn swagger_ui_parameters(mut self, parameters: Value) -> Self {
        let Value::Object(map) = parameters else {
            panic!("Swagger UI parameters must be a JSON object")
        };
        for (key, value) in map {
            assert!(
                !matches!(
                    key.as_str(),
                    "url"
                        | "urls"
                        | "configUrl"
                        | "spec"
                        | "dom_id"
                        | "domNode"
                        | "oauth2RedirectUrl"
                        | "validatorUrl"
                        | "queryConfigEnabled"
                ),
                "FastRust manages Swagger UI parameter '{key}'"
            );
            self.swagger_parameters.insert(key, value);
        }
        self
    }

    /// Set the schema path. `None` disables the schema and both viewers over HTTP.
    pub fn openapi_url<'a>(mut self, url: impl Into<Option<&'a str>>) -> Self {
        self.openapi_url = docs_path(url.into());
        self
    }

    /// Set the Swagger UI path, or `None` to disable this viewer.
    pub fn docs_url<'a>(mut self, url: impl Into<Option<&'a str>>) -> Self {
        self.docs_url = docs_path(url.into());
        self
    }

    /// Set the ReDoc path, or `None` to disable this viewer.
    pub fn redoc_url<'a>(mut self, url: impl Into<Option<&'a str>>) -> Self {
        self.redoc_url = docs_path(url.into());
        self
    }

    /// Edit the assembled document, for example to add webhooks, examples, license
    /// information, or a server variable. Runs at build time, not per request.
    pub fn transform_openapi(
        mut self,
        transform: impl Fn(&mut Value) + Send + Sync + 'static,
    ) -> Self {
        self.transforms.push(Arc::new(transform));
        self
    }

    /// Generate the OpenAPI 3.1 document without binding a socket.
    pub fn openapi(&self) -> Value {
        let mut registry = Schemas::default();
        let mut paths = Map::new();
        let visible = self.routes.iter().filter(|r| r.include_in_schema);
        let mut counts = HashMap::new();
        let mut reserved = HashSet::new();
        for route in visible.clone() {
            *counts.entry(&route.operation.id).or_insert(0usize) += 1;
            if !route.operation.inferred_id {
                assert!(
                    reserved.insert(route.operation.id.clone()),
                    "duplicate explicit operationId '{}'",
                    route.operation.id
                );
            }
        }
        reserved.extend(
            counts
                .iter()
                .filter(|(_, n)| **n == 1)
                .map(|(name, _)| (*name).clone()),
        );
        for route in visible {
            let path = route.path.replace("{*", "{");
            let method = route.method.as_str().to_ascii_lowercase();
            let entry = paths.entry(&path).or_insert_with(|| json!({}));
            assert!(
                entry.get(&method).is_none(),
                "duplicate route {} {}",
                route.method,
                path
            );
            let dependencies = self
                .dependencies
                .iter()
                .chain(&route.dependencies)
                .map(|d| d.describe);
            let mut operation = route.operation.render(
                &path,
                &mut registry,
                dependencies,
                self.validation_formatter.as_ref().map(|f| f.schema),
            );
            if route.operation.inferred_id && counts[&route.operation.id] > 1 {
                // Keep unique names unchanged. Versioned mounts or equal function
                // names in different modules receive the method and path once.
                let path_id = path
                    .trim_matches('/')
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                    .collect::<String>();
                let base = format!(
                    "{}_{}_{}",
                    route.operation.id,
                    method,
                    path_id.trim_matches('_')
                );
                let mut id = base.clone();
                let mut n = 2;
                while !reserved.insert(id.clone()) {
                    id = format!("{base}_{n}");
                    n += 1;
                }
                operation["operationId"] = json!(id);
            }
            for transform in &route.transforms {
                transform(&mut operation, &mut registry);
            }
            entry[&method] = operation;
        }

        let mut webhooks = Value::Object(Map::new());
        for event in &self.webhooks {
            event.insert(&mut webhooks[&event.name], &mut registry);
        }
        let mut doc = json!({
            "openapi": "3.1.0",
            "jsonSchemaDialect": "https://json-schema.org/draft/2020-12/schema",
            "info": {"title": self.title, "version": self.version},
            "paths": paths,
            "components": registry.components()
        });
        if !self.webhooks.is_empty() {
            doc["webhooks"] = webhooks;
        }
        if let Some(description) = &self.description {
            doc["info"]["description"] = json!(description);
        }
        if !self.servers.is_empty() {
            doc["servers"] = self.servers.iter().map(|url| json!({"url": url})).collect();
        }
        for transform in &self.transforms {
            transform(&mut doc);
        }
        doc
    }

    /// Start a TCP service with a shared dependency and graceful teardown.
    ///
    /// Startup finishes before any requests are served. Handlers use
    /// [`axum::Extension<T>`] to access the returned state. After the shutdown
    /// signal, axum stops accepting connections and drains active requests;
    /// only then is cleanup called. A startup error returns immediately and
    /// does not call cleanup. For custom middleware/lifecycle policies, use
    /// [`Self::into_router`] and `axum::serve` directly.
    pub async fn serve_with_lifespan<T, Cleanup>(
        self,
        listener: tokio::net::TcpListener,
        startup: impl Future<Output = std::io::Result<T>>,
        shutdown: impl Future<Output = ()> + Send + 'static,
        cleanup: impl FnOnce(T) -> Cleanup,
    ) -> std::io::Result<()>
    where
        T: Clone + Send + Sync + 'static,
        Cleanup: Future<Output = std::io::Result<()>>,
    {
        let router = self.into_router();
        let state = startup.await?;
        let serving = axum::serve(listener, router.layer(axum::Extension(state.clone())))
            .with_graceful_shutdown(shutdown)
            .await;
        let cleaned = cleanup(state).await;
        serving.and(cleaned)
    }

    /// Consume the builder, generating the contract once and returning an axum service.
    pub fn into_router(self) -> Router {
        let mut router = Router::new();
        let mut known_paths = HashSet::new();
        if self.redirect_slashes {
            known_paths.extend(self.routes.iter().map(|r| r.path.clone()));
        }
        if self.docs
            && let Some(openapi_url) = &self.openapi_url
        {
            if self.redirect_slashes {
                known_paths.insert(openapi_url.clone());
                #[cfg(feature = "docs-ui")]
                {
                    known_paths.extend(self.docs_url.iter().chain(&self.redoc_url).cloned());
                    if self.docs_url.is_some() {
                        known_paths.extend(
                            crate::docs_ui::SWAGGER_ASSETS
                                .iter()
                                .map(|s| (*s).to_owned()),
                        );
                    }
                    if self.redoc_url.is_some() {
                        known_paths.insert(crate::docs_ui::REDOC_ASSET.into());
                    }
                }
            }
            let schema =
                Bytes::from(serde_json::to_vec(&self.openapi()).expect("serialize OpenAPI JSON"));
            router = router.route(
                openapi_url,
                get(move || {
                    let body = schema.clone();
                    async move { ([(header::CONTENT_TYPE, "application/json")], body) }
                }),
            );
            #[cfg(feature = "docs-ui")]
            {
                router = crate::docs_ui::attach(
                    router,
                    openapi_url,
                    self.docs_url.as_deref(),
                    self.redoc_url.as_deref(),
                    &self.swagger_parameters,
                );
            }
        }
        for route in self.routes {
            // The outermost layer runs first: global, parent group, child group,
            // endpoint, then the handler's own extractors in signature order.
            let guards = self.dependencies.iter().chain(&route.dependencies);
            let needs_tasks = route.operation.background_tasks
                || guards.clone().any(|guard| guard.background_tasks);
            let mut handler = guards
                .rev()
                .fold(route.handler, |handler, d| (d.wrap)(handler));
            if needs_tasks {
                handler = handler.route_layer(axum::middleware::from_fn(
                    crate::background::background_task_scope,
                ));
            }
            router = router.route(&route.path, handler);
        }
        if let Some(formatter) = self.validation_formatter {
            router = router.layer(axum::middleware::map_response(move |response: Response| {
                let out = match (
                    response.status(),
                    response.extensions().get::<RequestError>(),
                ) {
                    (StatusCode::UNPROCESSABLE_ENTITY, Some(error)) => (formatter.response)(error),
                    _ => response,
                };
                std::future::ready(out)
            }));
        }
        if self.redirect_slashes && !known_paths.is_empty() {
            router = crate::slash::with_redirects(router, known_paths);
        }
        router
    }
}

// Documentation paths are static configuration and are embedded as relative
// links in HTML. Reject ambiguous paths and characters that require escaping.
fn docs_path(url: Option<&str>) -> Option<String> {
    url.map(|path| {
        assert!(
            path.starts_with('/')
                && !path.contains("//")
                && !path.split('/').any(|s| s == "." || s == "..")
                && path
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"/-_.~".contains(&c)),
            "expected a static absolute documentation path, got '{path}'"
        );
        path.to_owned()
    })
}
