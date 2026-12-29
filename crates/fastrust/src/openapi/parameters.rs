//! Parameters contributed by handlers, parent routers and dependencies.
use schemars::JsonSchema;
use serde_json::{Value, json};

use super::{OperationDoc, Schemas, captures};

impl OperationDoc {
    /// Describe a single query, path, header or cookie parameter. If several
    /// extractors read it, publish the narrower schema or the intersection of
    /// their constraints. Conflicting known types require a shared field type.
    pub fn parameter(&mut self, location: &str, name: &str, required: bool, schema: Value) {
        let required = location == "path" || (required && !self.optional);
        if let Some(existing) = self
            .parameters
            .iter_mut()
            .find(|p| p["name"] == name && p["in"] == location)
        {
            if required {
                existing["required"] = json!(true);
            }
            if parameter_schema_covers(&existing["schema"], &schema) {
                if let Some(description) = schema.get("description") {
                    existing["description"] = description.clone();
                }
                existing["schema"] = schema;
            } else if !parameter_schema_covers(&schema, &existing["schema"]) {
                existing["schema"] = intersect_parameters(&existing["schema"], &schema, existing["required"] == true).unwrap_or_else(|| panic!(
                    "incompatible declarations for {location} parameter '{name}' on '{}'; use the same field type and validation rules in both extractors",
                    self.path,
                ));
            }
        } else {
            let mut parameter = json!({"name": name, "in": location, "required": required});
            if let Some(description) = schema.get("description") {
                parameter["description"] = description.clone();
            }
            parameter["schema"] = schema;
            self.parameters.push(parameter);
        }
    }

    /// Expand a typed struct into named parameters; scalar and tuple path
    /// extractors use the capture names from the actual route.
    pub fn parameters<T: JsonSchema>(&mut self, location: &str, name: &str, schemas: &mut Schemas) {
        let schema = schemas.inline_input::<T>();
        if let Some(fields) = schema.get("properties").and_then(Value::as_object) {
            for (field, property) in fields {
                let is_path = location == "path";
                assert!(
                    !is_path || captures(&self.path).any(|capture| capture == field),
                    "path field '{field}' does not match a capture in '{}'",
                    self.path
                );
                let required = is_path
                    || schema["required"]
                        .as_array()
                        .is_some_and(|xs| xs.iter().any(|v| v == field));
                self.parameter(location, field, required, property.clone());
            }
        } else if location == "path" {
            let names: Vec<_> = captures(&self.path).map(str::to_owned).collect();
            if let Some(items) = schema.get("prefixItems").and_then(Value::as_array) {
                assert_eq!(
                    names.len(),
                    items.len(),
                    "path tuple length must match captures in '{}'",
                    self.path
                );
                for (capture, item) in names.iter().zip(items) {
                    self.parameter(location, capture, true, item.clone());
                }
            } else if let [capture] = names.as_slice() {
                self.parameter(location, capture, true, schema);
            } else {
                panic!(
                    "use a struct or tuple for multiple path captures in '{}'",
                    self.path
                );
            }
        } else {
            assert!(
                location != "query"
                    || !matches!(
                        simple_type(&schema),
                        Some("boolean" | "integer" | "number" | "string")
                    ),
                "scalar query parameter '{name}' on '{}' cannot be decoded; use Query<T> with a struct containing a named field",
                self.path,
            );
            self.parameter(location, name, true, schema);
        }
    }
}

fn annotation(key: &str) -> bool {
    matches!(
        key,
        "title" | "description" | "default" | "examples" | "deprecated" | "$comment"
    )
}

// Option<T> can have a two-element type array. Keep other unions and custom
// schemas opaque rather than guessing which wire representation they accept.
fn simple_type(schema: &Value) -> Option<&str> {
    let ty = schema.get("type")?;
    if let Some(name) = ty.as_str() {
        return Some(name);
    }
    match ty.as_array()?.as_slice() {
        [a, b] if a == "null" => b.as_str(),
        [a, b] if b == "null" => a.as_str(),
        _ => None,
    }
}

fn parameter_schema_covers(wider: &Value, narrower: &Value) -> bool {
    if wider == narrower || wider == &Value::Bool(true) {
        return true;
    }
    let Some(fields) = wider.as_object() else {
        return false;
    };
    // A string extractor accepts the wire spelling of any single primitive,
    // but not repeated keys or constraints imposed on the string itself.
    if simple_type(wider) == Some("string")
        && fields.keys().all(|key| key == "type" || annotation(key))
        && matches!(
            simple_type(narrower),
            Some("boolean" | "integer" | "number")
        )
    {
        return true;
    }
    fields.iter().all(|(key, limit)| {
        if annotation(key) || narrower.get(key) == Some(limit) {
            return true;
        }
        let Some(value) = narrower.get(key) else {
            return false;
        };
        if key == "type" {
            return limit
                .as_array()
                .is_some_and(|allowed| allowed.contains(value));
        }
        // Only compare like numeric representations. Preserve integer bounds
        // above 2^53 exactly instead of rounding them through a float.
        let integer = |n: &Value| {
            n.as_i64()
                .map(i128::from)
                .or_else(|| n.as_u64().map(i128::from))
        };
        let ordering = match (integer(value), integer(limit)) {
            (Some(a), Some(b)) => Some(a.cmp(&b)),
            (None, None) => value
                .as_f64()
                .zip(limit.as_f64())
                .and_then(|(a, b)| a.partial_cmp(&b)),
            _ => None,
        };
        match key.as_str() {
            "minimum" | "exclusiveMinimum" | "minLength" | "minItems" => {
                ordering.is_some_and(|o| o.is_ge())
            }
            "maximum" | "exclusiveMaximum" | "maxLength" | "maxItems" => {
                ordering.is_some_and(|o| o.is_le())
            }
            _ => false,
        }
    })
}

// Both extractors run. For overlapping rules (e.g. minimum on a guard and
// maximum on the handler) preserve the intersection instead of choosing one.
fn intersect_parameters(left: &Value, right: &Value, required: bool) -> Option<Value> {
    let ty = match (simple_type(left), simple_type(right)) {
        (Some(a), Some(b)) => {
            let nullable = |s: &Value| {
                s["type"]
                    .as_array()
                    .is_some_and(|t| t.iter().any(|v| v == "null"))
            };
            let kind = match (a, b) {
                _ if a == b => a,
                ("integer", "number") | ("number", "integer") => "integer",
                ("boolean", "integer" | "number") | ("integer" | "number", "boolean") => {
                    if nullable(left) && nullable(right) {
                        return Some(json!({"type": "null", "allOf": [left, right]}));
                    }
                    // Two defaulted fields still accept a request which omits
                    // the key, even if no provided value satisfies both.
                    return (!required).then_some(Value::Bool(false));
                }
                // The same key can be decoded as one array item, as raw text,
                // or as a typed scalar. An allOf of those JSON types would
                // reject every value even when their wire spellings overlap.
                _ => {
                    let rank = |kind| match kind {
                        "integer" | "number" | "boolean" => 3,
                        "string" => 2,
                        "array" => 1,
                        _ => 0,
                    };
                    return Some(if rank(a) > rank(b) {
                        also_parsed_as(left, right)
                    } else {
                        also_parsed_as(right, left)
                    });
                }
            };
            if nullable(left) && nullable(right) {
                json!([kind, "null"])
            } else {
                json!(kind)
            }
        }
        // A reference or a compound schema need not expose its wire type.
        _ => return Some(also_parsed_as(right, left)),
    };
    Some(json!({"type": ty, "allOf": [left, right]}))
}

fn also_parsed_as(primary: &Value, other: &Value) -> Value {
    let mut schema = if primary.is_object() {
        primary.clone()
    } else {
        json!({"allOf": [primary]})
    };
    let mut extra = schema["x-fastrust-also-parsed-as"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    extra.push(other.clone());
    schema["x-fastrust-also-parsed-as"] = Value::Array(extra);
    schema
}
