//! Shared component names and references for request and response schemas.
use schemars::{JsonSchema, SchemaGenerator, generate::SchemaSettings};
use serde_json::{Map, Value};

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

    pub(super) fn register_security(&mut self, name: &str, scheme: Value) {
        if let Some(previous) = self.security.get(name) {
            assert_eq!(previous, &scheme, "conflicting security scheme '{name}'");
        } else {
            self.security.insert(name.into(), scheme);
        }
    }

    pub(crate) fn components(self) -> Value {
        let mut definitions = Map::new();
        for (prefix, mut generator) in [("Input", self.input), ("Output", self.output)] {
            for (name, schema) in generator.take_definitions(false) {
                definitions.insert(
                    format!("{prefix}.{}", component_name(&name)),
                    qualify(schema, prefix),
                );
            }
        }
        let mut components = Map::new();
        components.insert("schemas".into(), Value::Object(definitions));
        components.insert("securitySchemes".into(), Value::Object(self.security));
        Value::Object(components)
    }
}
