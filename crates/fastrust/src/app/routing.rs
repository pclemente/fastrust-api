//! Turn the registered operations into axum routes and install opt-in layers.
use std::collections::{HashMap, HashSet};

use super::{Dependency, FastRust, Route, ValidationFormatter};
use crate::RequestError;
use axum::{
    Router,
    http::{Method, StatusCode, header},
    response::Response,
    routing::{MethodRouter, get},
};
use bytes::Bytes;

impl FastRust {
    fn documentation_routes(&self) -> Vec<(String, MethodRouter)> {
        let mut routes = Vec::new();
        if self.docs
            && let Some(url) = &self.openapi_url
        {
            let schema =
                Bytes::from(serde_json::to_vec(&self.openapi()).expect("serialize OpenAPI JSON"));
            routes.push((
                url.clone(),
                get(move || {
                    let body = schema.clone();
                    async move { ([(header::CONTENT_TYPE, "application/json")], body) }
                }),
            ));
            #[cfg(feature = "docs-ui")]
            crate::docs_ui::append_routes(
                &mut routes,
                url,
                self.docs_url.as_deref(),
                self.redoc_url.as_deref(),
                &self.swagger_parameters,
            );
        }
        routes
    }

    /// Consume the builder, generating the contract once and returning an axum service.
    pub fn into_router(mut self) -> Router {
        let docs = self.documentation_routes();
        let mut known_paths = HashSet::new();
        let mut mount = |router: Router, (path, handler): (String, MethodRouter)| {
            let router = router.route(&path, handler);
            if self.redirect_slashes {
                known_paths.insert(path);
            }
            router
        };
        let prepare = |route: Route| {
            route.into_handler(&self.dependencies, self.validation_formatter.as_ref())
        };

        // axum advertises HEAD on each GET. Bind an explicit HEAD to that
        // same method router, including on the built-in documentation paths.
        let mut heads = HashMap::new();
        for route in self.routes.extract_if(.., |r| r.method == Method::HEAD) {
            let (path, handler) = prepare(route);
            assert!(
                heads.insert(path.clone(), handler).is_none(),
                "duplicate route HEAD {path}"
            );
        }
        let pages = docs.into_iter().map(|route| (true, route));
        let operations = self
            .routes
            .into_iter()
            .map(|route| (route.method == Method::GET, prepare(route)));
        let mut router = Router::new();
        for (is_get, (path, mut handler)) in pages.chain(operations) {
            if is_get && let Some(head) = heads.remove(&path) {
                // Keep HEAD outermost so the body is stripped exactly once.
                handler = head.get_service(handler);
            }
            router = mount(router, (path, handler));
        }
        let remaining = heads.into_iter();
        #[cfg(feature = "mcp")]
        let remaining = remaining.chain(self.mcp_routes);
        let router = remaining.fold(router, mount);
        if known_paths.is_empty() {
            router
        } else {
            crate::slash::with_redirects(router, known_paths)
        }
    }
}

impl Route {
    fn into_handler(
        self,
        dependencies: &[Dependency],
        formatter: Option<&ValidationFormatter>,
    ) -> (String, MethodRouter) {
        // The outermost layer runs first: global, parent group, child group,
        // endpoint, then the handler's own extractors in signature order.
        let mut handler = self.handler;
        let mut needs_tasks = self.operation.background_tasks;
        let mut needs_scope = self.operation.request_scope;
        for guard in dependencies.iter().chain(&self.dependencies).rev() {
            needs_tasks |= guard.background_tasks;
            needs_scope |= guard.request_scope;
            handler = (guard.wrap)(handler);
        }
        if let Some(formatter) = formatter {
            // Format rejections from guards as well as handler inputs. The
            // outer resource scope must wrap the body that actually ships.
            let format = formatter.response.clone();
            handler =
                handler.route_layer(axum::middleware::map_response(move |response: Response| {
                    let error = response.extensions().get::<RequestError>();
                    std::future::ready(match (response.status(), error) {
                        (StatusCode::UNPROCESSABLE_ENTITY, Some(error)) => format(error),
                        _ => response,
                    })
                }));
        }
        if needs_tasks {
            handler = handler.route_layer(axum::middleware::from_fn(
                crate::background::background_task_scope,
            ));
        }
        if needs_scope {
            handler =
                handler.route_layer(axum::middleware::from_fn(crate::dependency::request_scope));
        }
        (self.path, handler)
    }
}
