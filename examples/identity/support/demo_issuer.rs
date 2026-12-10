//! Local test issuer. This module is not part of the resource server.
use ed25519_dalek::{
    SigningKey,
    pkcs8::{EncodePrivateKey, EncodePublicKey},
};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode, get_current_timestamp};
use serde_json::{Value, json};

pub const ISSUER: &str = "https://issuer.example.invalid";
pub const AUDIENCE: &str = "reports-api";

pub struct DemoIssuer {
    pub public_pem: String,
    signing: EncodingKey,
}
impl DemoIssuer {
    pub fn fresh() -> Result<Self, Box<dyn std::error::Error>> {
        let mut seed = [0; 32];
        getrandom::fill(&mut seed).map_err(|err| std::io::Error::other(err.to_string()))?;
        let key = SigningKey::from_bytes(&seed);
        let public_pem = key.verifying_key().to_public_key_pem(Default::default())?;
        let private_pem = key.to_pkcs8_pem(Default::default())?;
        let signing = EncodingKey::from_ed_pem(private_pem.as_bytes())?;
        Ok(Self {
            public_pem,
            signing,
        })
    }

    pub fn claims(scope: &str) -> Value {
        let now = get_current_timestamp();
        json!({"iss":ISSUER, "aud":AUDIENCE, "sub":"demo-reader", "scope":scope, "iat":now, "exp":now + 300})
    }

    pub fn sign(&self, claims: &Value, token_type: &str) -> jsonwebtoken::errors::Result<String> {
        let mut header = Header::new(Algorithm::EdDSA);
        header.typ = Some(token_type.to_owned());
        encode(&header, claims, &self.signing)
    }
}
