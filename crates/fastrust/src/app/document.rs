//! Assemble a single contract for every visible route, including nested mounts.
use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::FastRust;
use crate::Schemas;

impl FastRust {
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
            "info": {"title": self.title, "version": self.version}
        });
        // Move the assembled trees into the root. Passing them through json!
        // would serialize a second in-memory copy of every operation.
        doc["paths"] = Value::Object(paths);
        doc["components"] = registry.components();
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
}
