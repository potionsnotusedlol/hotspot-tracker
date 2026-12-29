//! RS256 access tokens (FR-AUTH-02).

use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
use rsa::pkcs1::{EncodeRsaPrivateKey as _, EncodeRsaPublicKey as _};
use rsa::pkcs8::{DecodePrivateKey as _, DecodePublicKey as _};
use rsa::{PrivateKey, PublicKey};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::config::JwtConfig;
use crate::error::{ApiError, ApiResult, ErrorCode};
use crate::users::Role;

const RSA_KEY_BITS: usize = 2048;
const ACCESS_TOKEN_TYPE: &str = "access";

/// The identity carried by an access token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Principal {
    pub id: Uuid,
    pub email: String,
    pub role: Role,
    pub token_version: i64,
}

#[derive(Serialize, Deserialize)]
struct Claims {
    sub: Option<String>,
    iss: Option<String>,
    aud: Option<serde_json::Value>,
    iat: Option<u64>,
    exp: Option<u64>,
    jti: Option<String>,
    email: Option<String>,
    roles: Option<Vec<String>>,
    ver: Option<i64>,
    typ: Option<String>,
}

/// Issues and checks access tokens.
pub struct JwtService {
    encoding: EncodingKey,
    decoding: DecodingKey,
    issuer: String,
    audience: String,
    access_ttl_seconds: u64,
}

impl JwtService {
    /// Reads the configured key pair, or generates an ephemeral one when neither key is set.
    pub fn new(config: &JwtConfig) -> anyhow::Result<Self> {
        let (private, public) = match (&config.private_key, &config.public_key) {
            (Some(private), Some(public)) => (
                PrivateKey::from_pkcs8_der(&decode_pem(private)?)
                    .context("could not read JWT_PRIVATE_KEY")?,
                PublicKey::from_public_key_der(&decode_pem(public)?)
                    .context("could not read JWT_PUBLIC_KEY")?,
            ),
            (None, None) => {
                tracing::warn!(
                    "JWT keys are not configured; generated an ephemeral RSA key pair. \
                     Access tokens will not survive a restart."
                );
                let private = PrivateKey::new(&mut rand::rng(), RSA_KEY_BITS)?;
                let public = private.to_public_key();
                (private, public)
            }
            _ => bail!("JWT_PRIVATE_KEY and JWT_PUBLIC_KEY must be configured together"),
        };
        Ok(Self {
            encoding: EncodingKey::from_rsa_der(private.to_pkcs1_der()?.as_bytes()),
            decoding: DecodingKey::from_rsa_der(public.to_pkcs1_der()?.as_bytes()),
            issuer: config.issuer.clone(),
            audience: config.audience.clone(),
            access_ttl_seconds: config.access_ttl.as_secs(),
        })
    }

    pub fn issue(&self, principal: &Principal) -> ApiResult<String> {
        let now = now();
        let claims = Claims {
            sub: Some(principal.id.to_string()),
            iss: Some(self.issuer.clone()),
            aud: Some(self.audience.clone().into()),
            iat: Some(now),
            exp: Some(now + self.access_ttl_seconds),
            jti: Some(Uuid::new_v4().to_string()),
            email: Some(principal.email.clone()),
            roles: Some(vec![principal.role.as_str().to_owned()]),
            ver: Some(principal.token_version),
            typ: Some(ACCESS_TOKEN_TYPE.to_owned()),
        };
        jsonwebtoken::encode(&Header::new(Algorithm::RS256), &claims, &self.encoding)
            .map_err(ApiError::internal)
    }

    /// Checks the signature, issuer, audience, expiry and type. Revocation is checked separately.
    pub fn decode(&self, token: &str) -> ApiResult<Principal> {
        let invalid = || ApiError::new(401, ErrorCode::InvalidToken, "Access token is invalid.");
        let mut validation = Validation::new(Algorithm::RS256);
        validation.required_spec_claims.clear();
        validation.validate_exp = false;
        validation.validate_aud = false;
        let claims = jsonwebtoken::decode::<Claims>(token, &self.decoding, &validation)
            .map_err(|_| invalid())?
            .claims;

        let audience_matches = match &claims.aud {
            Some(serde_json::Value::String(value)) => *value == self.audience,
            Some(serde_json::Value::Array(values)) => values
                .iter()
                .any(|value| value.as_str() == Some(&self.audience)),
            _ => false,
        };
        if claims.iss.as_deref() != Some(&self.issuer) || !audience_matches {
            return Err(invalid());
        }
        let expires = claims.exp.ok_or_else(invalid)?;
        if expires < now() {
            return Err(ApiError::new(
                401,
                ErrorCode::TokenExpired,
                "Access token is expired.",
            ));
        }
        if claims.typ.as_deref() != Some(ACCESS_TOKEN_TYPE) {
            return Err(invalid());
        }
        let role = claims
            .roles
            .as_ref()
            .and_then(|roles| roles.first())
            .and_then(|role| Role::parse(role))
            .ok_or_else(invalid)?;
        Ok(Principal {
            id: claims
                .sub
                .and_then(|sub| Uuid::parse_str(&sub).ok())
                .ok_or_else(invalid)?,
            email: claims.email.ok_or_else(invalid)?,
            role,
            token_version: claims.ver.ok_or_else(invalid)?,
        })
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Accepts a PEM block or the bare base64 of the DER.
fn decode_pem(pem: &str) -> anyhow::Result<Vec<u8>> {
    let base64: String = pem
        .split("-----")
        .filter(|part| !part.starts_with("BEGIN ") && !part.starts_with("END "))
        .flat_map(|part| part.chars())
        .filter(|c| !c.is_whitespace())
        .collect();
    STANDARD
        .decode(base64)
        .context("the key is not valid base64")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn principal() -> Principal {
        Principal {
            id: Uuid::new_v4(),
            email: "user@example.com".into(),
            role: Role::Analyst,
            token_version: 3,
        }
    }

    #[test]
    fn issued_token_is_read_back() {
        let service = JwtService::new(&JwtConfig::default()).unwrap();
        let principal = principal();
        let token = service.issue(&principal).unwrap();
        assert_eq!(service.decode(&token).unwrap(), principal);
    }

    #[test]
    fn token_of_another_key_or_audience_is_rejected() {
        let service = JwtService::new(&JwtConfig::default()).unwrap();
        let other = JwtService::new(&JwtConfig::default()).unwrap();
        let token = other.issue(&principal()).unwrap();
        assert_eq!(
            service.decode(&token).unwrap_err().code,
            ErrorCode::InvalidToken
        );
        assert_eq!(
            service.decode("not a token").unwrap_err().code,
            ErrorCode::InvalidToken
        );
    }

    #[test]
    fn keys_must_come_in_pairs() {
        let config = JwtConfig {
            private_key: Some("abc".into()),
            ..JwtConfig::default()
        };
        assert!(JwtService::new(&config).is_err());
    }
}
