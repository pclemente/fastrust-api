//! Types contributed by extractors and response types to the OpenAPI document.

use axum::http::StatusCode;
use schemars::{JsonSchema, SchemaGenerator, generate::SchemaSettings};
use serde_json::{Map, Value, json};

/// Describe the part of a request consumed by an axum extractor.
pub trait ApiInput {
    /// Set this for a dependency that reads [`crate::BackgroundTasks`]
    /// internally. Other endpoints need no queue or task middleware.
    const USES_BACKGROUND_TASKS: bool = false;

    fn describe_input(name: &str, op: &mut OperationDoc, schemas: &mut Schemas);
}

/// Describe the HTTP responses a handler may return.
pub trait ApiOutput {
    fn describe_output(op: &mut OperationDoc, schemas: &mut Schemas);
}

/// Shared schema registry for one document. Input and output schemas honor their
/// respective Serde contracts (including rename and skip_serializing).
pub struct Schemas {
    input: SchemaGenerator,
    output: SchemaGenerator,
    security: Map<String, Value>,
}

impl Default for Schemas {
    fn default() -> Self {
        let mut settings = SchemaSettings::draft2020_12();
        settings.definitions_path = "/components/schemas".into();
        Self {
            input: settings.clone().for_deserialize().into_generator(),
            output: settings.for_serialize().into_generator(),
            security: Map::new(),
        }
    }
}

const REF_PREFIX: &str = "#/components/schemas/";

// OpenAPI component keys allow only letters, digits, dots, hyphens and
// underscores. Use an injective escape for renamed/generic model names,
// including any literal name that starts with our escape marker.
fn component_name(name: &str) -> String {
    const MARKER: &str = "encoded-";
    if !name.is_empty()
        && !name.starts_with(MARKER)
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
    {
        return name.into();
    }
    use std::fmt::Write;
    let mut key = String::from(MARKER);
    for byte in name.bytes() {
        write!(key, "{byte:02x}").expect("writing to a String cannot fail");
    }
    key
}

// Keep separate namespaces: the same Rust type can serialize and deserialize
// differently, even if its own schema only refers to another asymmetric type.
fn qualify(mut schema: Value, namespace: &str) -> Value {
    fn visit(schema: &mut Value, namespace: &str) {
        let Some(map) = schema.as_object_mut() else {
            return;
        };
        if let Some(Value::String(reference)) = map.get_mut("$ref")
            && let Some(name) = reference.strip_prefix(REF_PREFIX)
        {
            // A schema ref is a URI fragment containing a JSON Pointer.
            // Decode just the component segment; leave any sub-pointer intact.
            let (encoded, suffix) = name
                .split_once('/')
                .map_or((name, ""), |(head, _)| (head, &name[head.len()..]));
            let decoded = percent_encoding::percent_decode_str(encoded).decode_utf8_lossy();
            let raw = decoded.replace("~1", "/").replace("~0", "~");
            *reference = format!("{REF_PREFIX}{namespace}.{}{suffix}", component_name(&raw));
        }
        // Visit only schema-bearing keywords. An example or default value
        // containing a literal "$ref" is data and must remain unchanged.
        for key in [
            "$defs",
            "definitions",
            "properties",
            "patternProperties",
            "dependentSchemas",
        ] {
            if let Some(Value::Object(named)) = map.get_mut(key) {
                named.values_mut().for_each(|s| visit(s, namespace));
            }
        }
        for key in ["allOf", "anyOf", "oneOf", "prefixItems"] {
            if let Some(Value::Array(list)) = map.get_mut(key) {
                list.iter_mut().for_each(|s| visit(s, namespace));
            }
        }
        for key in [
            "items",
            "contains",
            "additionalProperties",
            "unevaluatedProperties",
            "unevaluatedItems",
            "propertyNames",
            "if",
            "then",
            "else",
            "not",
            "contentSchema",
        ] {
            if let Some(value) = map.get_mut(key) {
                visit(value, namespace);
            }
        }
    }
    visit(&mut schema, namespace);
    schema
}

impl Schemas {
    /// Register a deserialized type and return its OpenAPI schema or reference.
    pub fn input<T: JsonSchema>(&mut self) -> Value {
        qualify(self.input.subschema_for::<T>().into(), "Input")
    }

    /// Expand the top-level input model inline; nested references are registered
    /// and qualified in this document. Useful for form and parameter models.
    pub fn inline_input<T: JsonSchema>(&mut self) -> Value {
        qualify(T::json_schema(&mut self.input).into(), "Input")
    }

    /// Register a serialized type and return its OpenAPI schema or reference.
    pub fn output<T: JsonSchema>(&mut self) -> Value {
        qualify(self.output.subschema_for::<T>().into(), "Output")
    }

    pub(crate) fn components(self) -> Value {
        let mut definitions = Map::new();
        for (prefix, generator) in [("Input", self.input), ("Output", self.output)] {
            for (name, schema) in generator.definitions() {
                definitions.insert(
                    format!("{prefix}.{}", component_name(name)),
                    qualify(schema.clone(), prefix),
                );
            }
        }
        json!({"schemas": definitions, "securitySchemes": self.security})
    }
}

type DescribeInput = fn(&str, &mut OperationDoc, &mut Schemas);
pub(crate) type DescribeOutput = fn(&mut OperationDoc, &mut Schemas);

/// Metadata recorded by an endpoint macro. Schemas are evaluated at startup,
/// against one registry shared by all routes.
#[derive(Clone)]
pub struct Operation {
    pub(crate) id: String,
    pub(crate) inferred_id: bool,
    pub(crate) background_tasks: bool,
    inputs: Vec<(String, DescribeInput)>,
    output: Option<DescribeOutput>,
    additional: Vec<(u16, DescribeOutput)>,
    inherited: Vec<(u16, DescribeOutput)>,
    status: Option<u16>,
    summary: Option<String>,
    description: Option<String>,
    tags: Vec<String>,
    deprecated: bool,
}

impl Operation {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            inferred_id: false,
            background_tasks: false,
            inputs: Vec::new(),
            output: None,
            additional: Vec::new(),
            inherited: Vec::new(),
            status: None,
            summary: None,
            description: None,
            tags: Vec::new(),
            deprecated: false,
        }
    }

    /// Construct metadata with a default operation ID derived from a function
    /// name. The app resolves collisions when distinct operations share a name.
    pub fn inferred(id: impl Into<String>) -> Self {
        let mut operation = Self::new(id);
        operation.inferred_id = true;
        operation
    }

    pub fn input<T: ApiInput>(&mut self, name: &str) {
        self.background_tasks |= T::USES_BACKGROUND_TASKS;
        self.inputs.push((name.into(), T::describe_input));
    }

    pub fn output<T: ApiOutput>(&mut self) {
        self.output = Some(T::describe_output);
    }

    pub fn opaque_output(&mut self) {
        self.output = Some(|op, _| op.primary = Primary::Dynamic);
    }

    pub fn response<T: ApiOutput>(&mut self, status: u16) {
        self.additional.push((status, T::describe_output));
    }

    pub(crate) fn inherit_responses(&mut self, common: &[(u16, DescribeOutput)]) {
        // A child router is mounted before its parent. Keep that order so its
        // defaults get the first claim on statuses the endpoint didn't describe.
        self.inherited.extend_from_slice(common);
    }

    pub fn status(&mut self, status: u16) {
        assert!(
            (200..400).contains(&status),
            "expected a 2xx or 3xx primary status"
        );
        self.status = Some(status);
    }

    pub fn summary(&mut self, value: impl Into<String>) {
        self.summary = Some(value.into());
    }

    pub fn description(&mut self, value: impl Into<String>) {
        self.description = Some(value.into());
    }

    pub fn tag(&mut self, value: impl Into<String>) {
        let value = value.into();
        if !self.tags.contains(&value) {
            self.tags.push(value);
        }
    }

    pub fn deprecated(&mut self, value: bool) {
        self.deprecated = value;
    }

    pub(crate) fn render(
        &self,
        path: &str,
        registry: &mut Schemas,
        dependencies: impl Iterator<Item = DescribeInput>,
        validation_schema: Option<fn(&mut Schemas) -> Value>,
    ) -> Value {
        let mut op = OperationDoc::new(path);
        for describe in dependencies {
            describe("dependency", &mut op, registry);
        }
        for (name, describe) in &self.inputs {
            describe(name, &mut op, registry);
        }
        if let Some(describe) = self.output {
            describe(&mut op, registry);
        }

        if op.has_validation_error
            && let Some(schema) = validation_schema
        {
            op.response(
                422,
                "Validation error",
                "application/json",
                schema(registry),
            );
        }
        // An opaque extractor can still read a path capture. OpenAPI requires
        // every capture to have a corresponding required path parameter.
        for name in captures(path) {
            if !op
                .parameters
                .iter()
                .any(|p| p["in"] == "path" && p["name"] == name)
            {
                op.parameter("path", name, true, json!({"type": "string"}));
            }
        }
        let primary = self.status.map_or(op.primary, Primary::Exact);
        let (key, response) = match primary {
            Primary::Exact(code) => (
                code.to_string(),
                for_status(
                    op.success_response
                        .take()
                        .unwrap_or_else(|| bare_response(code)),
                    code,
                ),
            ),
            Primary::RedirectRange => (
                "3XX".into(),
                op.success_response.take().expect("redirect documentation"),
            ),
            Primary::Dynamic => (
                "default".into(),
                op.success_response
                    .take()
                    .unwrap_or_else(|| json!({"description":"Application-defined response"})),
            ),
        };
        op.responses.insert(key, response);
        let mut describe_response = |status, describe: DescribeOutput| {
            let mut extra = OperationDoc::new(path);
            describe(&mut extra, registry);
            let value = extra
                .success_response
                .unwrap_or_else(|| bare_response(status));
            for_status(value, status)
        };
        for &(status, describe) in &self.additional {
            op.responses
                .insert(status.to_string(), describe_response(status, describe));
        }
        for &(status, describe) in &self.inherited {
            op.responses
                .entry(status.to_string())
                .or_insert_with(|| describe_response(status, describe));
        }
        let mut doc = json!({"operationId": self.id, "responses": op.responses});
        if let Some(text) = &self.summary {
            doc["summary"] = json!(text);
        }
        if let Some(text) = &self.description {
            doc["description"] = json!(text);
        }
        if !self.tags.is_empty() {
            doc["tags"] = json!(self.tags);
        }
        if self.deprecated {
            doc["deprecated"] = json!(true);
        }
        if !op.parameters.is_empty() {
            doc["parameters"] = Value::Array(op.parameters);
        }
        if let Some(body) = op.request_body {
            doc["requestBody"] = body;
        }
        if !op.security.is_empty() {
            doc["security"] = if op.security == op.required_security {
                json!([op.security])
            } else {
                json!([op.security, op.required_security])
            };
        }
        doc
    }
}

fn captures(path: &str) -> impl Iterator<Item = &str> {
    path.split('/').filter_map(|segment| {
        // matchit permits a static prefix before a capture ("/job-{id}").
        // Doubled braces denote a literal brace, not a second parameter.
        if segment.ends_with("}}") {
            return None;
        }
        let (_, name) = segment.strip_suffix('}')?.rsplit_once('{')?;
        Some(name)
    })
}

fn bare_response(status: u16) -> Value {
    let description = StatusCode::from_u16(status)
        .ok()
        .and_then(|s| s.canonical_reason())
        .unwrap_or("Response");
    json!({"description": description})
}

fn for_status(mut response: Value, status: u16) -> Value {
    if matches!(status, 204 | 205 | 304) || status < 200 {
        response
            .as_object_mut()
            .expect("response object")
            .remove("content");
    }
    response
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

#[derive(Clone, Copy)]
enum Primary {
    Exact(u16),
    RedirectRange,
    Dynamic,
}

/// Builder passed to extractor and response descriptions.
pub struct OperationDoc {
    path: String,
    parameters: Vec<Value>,
    request_body: Option<Value>,
    primary: Primary,
    success_response: Option<Value>,
    responses: Map<String, Value>,
    security: Map<String, Value>,
    required_security: Map<String, Value>,
    optional: bool,
    has_validation_error: bool,
}

impl OperationDoc {
    fn new(path: &str) -> Self {
        Self {
            path: path.into(),
            parameters: Vec::new(),
            request_body: None,
            primary: Primary::Exact(200),
            success_response: None,
            responses: Map::new(),
            security: Map::new(),
            required_security: Map::new(),
            optional: false,
            has_validation_error: false,
        }
    }

    /// Add a request body with a schema for the given content type.
    pub fn body(&mut self, required: bool, media_type: &str, schema: Value) {
        self.request_body = Some(
            json!({"required": required && !self.optional, "content": {media_type: {"schema": schema}}}),
        );
    }

    pub fn json_body<T: JsonSchema>(&mut self, schemas: &mut Schemas) {
        let mut schema = schemas.input::<T>();
        if self.optional {
            schema = json!({"anyOf": [schema, {"type": "null"}]});
        }
        self.body(true, "application/json", schema);
    }

    pub fn form_body<T: JsonSchema>(&mut self, schemas: &mut Schemas) {
        let schema = schemas.input::<T>();
        self.body(true, "application/x-www-form-urlencoded", schema);
        #[cfg(feature = "multipart")]
        if let Some(body) = &mut self.request_body {
            body["content"]["multipart/form-data"] =
                body["content"]["application/x-www-form-urlencoded"].clone();
        }
    }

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
            let mut parameter =
                json!({"name": name, "in": location, "required": required, "schema": schema});
            if let Some(description) = schema.get("description") {
                parameter["description"] = description.clone();
            }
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

    pub fn success(&mut self, description: &str, media_type: &str, schema: Value) {
        self.success_response =
            Some(json!({"description": description, "content": {media_type: {"schema": schema}}}));
    }

    /// Describe a Location response with an exact status or the OpenAPI 3XX range.
    pub fn redirect(&mut self, status: Option<u16>) {
        self.primary = status.map_or(Primary::RedirectRange, Primary::Exact);
        self.success_response = Some(json!({
            "description": "Redirect to the location in the response header",
            "headers": {"Location":{"required":true, "schema":{"type":"string","format":"uri-reference"}}}
        }));
    }

    /// Document an additional response without a body.
    pub fn empty_response(&mut self, status: u16, description: &str) {
        self.responses
            .insert(status.to_string(), json!({"description":description}));
    }

    pub fn json_response<T: JsonSchema>(&mut self, schemas: &mut Schemas) {
        self.success(
            "Successful response",
            "application/json",
            schemas.output::<T>(),
        );
    }

    pub fn response(&mut self, status: u16, description: &str, media_type: &str, schema: Value) {
        self.responses.insert(
            status.to_string(),
            for_status(
                json!({
                    "description": description, "content": {media_type: {"schema": schema}}
                }),
                status,
            ),
        );
    }

    pub fn json_error<T: JsonSchema>(
        &mut self,
        status: u16,
        description: &str,
        schemas: &mut Schemas,
    ) {
        self.response(
            status,
            description,
            "application/json",
            schemas.output::<T>(),
        );
    }

    pub fn validation_error(&mut self) {
        self.has_validation_error = true;
        self.response(422, "Validation error", "application/json", json!({
            "type": "object", "required": ["detail"],
            "properties": {"detail": {"type": "array", "items": {
                "type": "object", "required": ["loc", "msg", "type"], "properties": {
                    "loc": {"type": "array", "items": {"anyOf": [{"type": "string"}, {"type": "integer"}]}},
                    "msg": {"type": "string"}, "type": {"type": "string"}, "ctx": {"type": "object"}
                }
            }}}
        }));
    }

    /// Require a named security scheme. Multiple required schemes on a route are ANDed.
    pub fn security(&mut self, name: &str, scheme: Value, schemas: &mut Schemas) {
        self.security_scopes(name, scheme, &[], schemas);
    }

    /// Require OAuth2/OpenID scopes; repeated requirements accumulate on the same scheme.
    pub fn security_scopes(
        &mut self,
        name: &str,
        scheme: Value,
        scopes: &[&str],
        schemas: &mut Schemas,
    ) {
        if let Some(previous) = schemas.security.insert(name.to_owned(), scheme.clone()) {
            assert_eq!(previous, scheme, "conflicting security scheme '{name}'");
        }
        let add = |requirements: &mut Map<String, Value>| {
            let needed = requirements
                .entry(name)
                .or_insert_with(|| json!([]))
                .as_array_mut()
                .expect("scope list");
            for scope in scopes {
                if !needed.iter().any(|existing| existing == *scope) {
                    needed.push(json!(scope));
                }
            }
        };
        add(&mut self.security);
        if !self.optional {
            add(&mut self.required_security);
        }
    }
}

impl<T> ApiInput for axum::Extension<T> {
    fn describe_input(_: &str, _: &mut OperationDoc, _: &mut Schemas) {}
}

impl ApiInput for axum::extract::State<()> {
    fn describe_input(_: &str, _: &mut OperationDoc, _: &mut Schemas) {}
}

impl<T: ApiInput> ApiInput for Option<T> {
    const USES_BACKGROUND_TASKS: bool = T::USES_BACKGROUND_TASKS;
    fn describe_input(name: &str, op: &mut OperationDoc, schemas: &mut Schemas) {
        let originally_optional = op.optional;
        op.optional = true;
        T::describe_input(name, op, schemas);
        op.optional = originally_optional;
    }
}

impl<T: ApiOutput, E: ApiOutput> ApiOutput for Result<T, E> {
    fn describe_output(op: &mut OperationDoc, schemas: &mut Schemas) {
        T::describe_output(op, schemas);
        let mut errors = OperationDoc::new(&op.path);
        E::describe_output(&mut errors, schemas);
        op.has_validation_error |= errors.has_validation_error;
        op.responses.extend(errors.responses);
    }
}

impl<T: JsonSchema> ApiOutput for axum::Json<T> {
    fn describe_output(op: &mut OperationDoc, schemas: &mut Schemas) {
        op.json_response::<T>(schemas);
    }
}

macro_rules! opaque_output {
    ($($ty:ty),+ $(,)?) => {$(
        impl ApiOutput for $ty {
            fn describe_output(_: &mut OperationDoc, _: &mut Schemas) {}
        }
    )+};
}

opaque_output!((), std::convert::Infallible);

impl ApiOutput for StatusCode {
    fn describe_output(op: &mut OperationDoc, _: &mut Schemas) {
        op.primary = Primary::Dynamic;
    }
}

impl ApiOutput for axum::response::Response {
    fn describe_output(op: &mut OperationDoc, _: &mut Schemas) {
        op.primary = Primary::Dynamic;
    }
}

impl ApiOutput for axum::response::Redirect {
    fn describe_output(op: &mut OperationDoc, _: &mut Schemas) {
        op.redirect(None);
    }
}

impl ApiOutput for String {
    fn describe_output(op: &mut OperationDoc, _: &mut Schemas) {
        op.success(
            "Successful response",
            "text/plain",
            json!({"type": "string"}),
        );
    }
}

impl ApiOutput for &str {
    fn describe_output(op: &mut OperationDoc, schemas: &mut Schemas) {
        String::describe_output(op, schemas);
    }
}

impl<T> ApiOutput for axum::response::Html<T> {
    fn describe_output(op: &mut OperationDoc, _: &mut Schemas) {
        op.success(
            "Successful response",
            "text/html",
            json!({"type": "string"}),
        );
    }
}

impl ApiOutput for bytes::Bytes {
    fn describe_output(op: &mut OperationDoc, _: &mut Schemas) {
        op.success("Successful response", "application/octet-stream", json!({}));
    }
}

impl<T: ApiOutput> ApiOutput for (StatusCode, T) {
    fn describe_output(op: &mut OperationDoc, schemas: &mut Schemas) {
        T::describe_output(op, schemas);
        op.primary = Primary::Dynamic;
    }
}
impl<T: ApiOutput> ApiOutput for (http::HeaderMap, T) {
    fn describe_output(op: &mut OperationDoc, schemas: &mut Schemas) {
        T::describe_output(op, schemas);
    }
}

macro_rules! opaque_input {
    ($($ty:ty),+ $(,)?) => {$(
        impl ApiInput for $ty {
            fn describe_input(_: &str, _: &mut OperationDoc, _: &mut Schemas) {}
        }
    )+};
}
opaque_input!(
    http::HeaderMap,
    http::Method,
    http::Uri,
    axum::extract::OriginalUri
);
