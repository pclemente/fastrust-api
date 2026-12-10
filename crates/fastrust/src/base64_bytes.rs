//! Binary fields in JSON, compatible with Pydantic's base64 bytes model setting.
use base64::{
    Engine, alphabet,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig, general_purpose::URL_SAFE},
};
use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};
use std::borrow::Cow;

/// Bytes represented as a base64 string in JSON. Accepts either RFC 4648
/// alphabet with or without padding and emits padded, URL-safe base64.
/// For large payloads prefer multipart or a streaming HTTP body.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Base64Bytes(pub Vec<u8>);

impl Serialize for Base64Bytes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&URL_SAFE.encode(&self.0))
    }
}
impl<'de> Deserialize<'de> for Base64Bytes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        const CONFIG: GeneralPurposeConfig =
            GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent);
        let value = Cow::<'de, str>::deserialize(deserializer)?;
        let alphabet = if value.contains(['+', '/']) {
            &alphabet::STANDARD
        } else {
            &alphabet::URL_SAFE
        };
        GeneralPurpose::new(alphabet, CONFIG)
            .decode(value.as_bytes())
            .map(Self)
            .map_err(|_| D::Error::custom("invalid base64 bytes"))
    }
}
impl JsonSchema for Base64Bytes {
    fn schema_name() -> Cow<'static, str> {
        "Base64Bytes".into()
    }
    fn inline_schema() -> bool {
        true
    }
    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({"type":"string", "format":"base64url"})
    }
}
