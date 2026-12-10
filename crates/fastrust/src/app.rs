use std::{collections::HashSet, sync::Arc};

use axum::{
    Router,
    http::{Method, header},
    routing::{MethodRouter, get},
};
use bytes::Bytes;
use serde_json::{Map, Value, json};

use crate::{Operation, Schemas};

/// One runtime route paired with its documentation. Normally created by an
/// endpoint attribute such as `#[get("/items")]`.
#[derive(Clone)]
pub struct Route {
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
            include_in_schema: true,
            method,
            path: path.into(),
            handler,
            operation,
        }
    }
    /// Keep an endpoint routable while optionally omitting it from OpenAPI.
    pub fn include_in_schema(mut self, include: bool) -> Self {
        self.include_in_schema = include;
        self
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
    routes: Vec<Route>,
    tags: Vec<String>,
}

impl ApiRouter {
    pub fn new() -> Self {
        Self::default()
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
            for tag in &self.tags {
                route.operation.tag(tag);
            }
            route
        })
    }
}

type RouteTransform = Arc<dyn Fn(&mut Value, &mut Schemas) + Send + Sync>;
type Transform = Arc<dyn Fn(&mut Value) + Send + Sync>;

/// Application metadata, handlers and documentation.
#[derive(Clone)]
pub struct FastRust {
    title: String,
    version: String,
    description: Option<String>,
    routes: Vec<Route>,
    servers: Vec<String>,
    transforms: Vec<Transform>,
    docs: bool,
    redirect_slashes: bool,
    openapi_url: Option<String>,
    docs_url: Option<String>,
    redoc_url: Option<String>,
}

impl FastRust {
    pub fn new(title: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            version: version.into(),
            description: None,
            routes: Vec::new(),
            servers: Vec::new(),
            transforms: Vec::new(),
            docs: true,
            redirect_slashes: true,
            openapi_url: Some("/openapi.json".into()),
            docs_url: Some("/docs".into()),
            redoc_url: Some("/redoc".into()),
        }
    }

    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Add a server URL (or a proxy mount such as `"/api/v1"`) to the contract.
    pub fn server(mut self, url: impl Into<String>) -> Self {
        self.servers.push(url.into());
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
        let mut ids = HashSet::new();
        for route in self.routes.iter().filter(|r| r.include_in_schema) {
            let path = route.path.replace("{*", "{");
            let method = route.method.as_str().to_ascii_lowercase();
            assert!(
                ids.insert(&route.operation.id),
                "duplicate operationId '{}'; set operation_id on one handler",
                route.operation.id
            );
            let entry = paths.entry(&path).or_insert_with(|| json!({}));
            assert!(
                entry.get(&method).is_none(),
                "duplicate route {} {}",
                route.method,
                path
            );
            let mut operation = route.operation.render(&path, &mut registry);
            for transform in &route.transforms {
                transform(&mut operation, &mut registry);
            }
            entry[&method] = operation;
        }

        let mut doc = json!({
            "openapi": "3.1.0",
            "jsonSchemaDialect": "https://json-schema.org/draft/2020-12/schema",
            "info": {"title": self.title, "version": self.version},
            "paths": paths,
            "components": registry.components()
        });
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
                );
            }
        }
        for route in self.routes {
            router = router.route(&route.path, route.handler);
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
