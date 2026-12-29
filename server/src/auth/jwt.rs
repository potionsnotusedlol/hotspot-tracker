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
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use rsa::pkcs8::{EncodePrivateKey as _, EncodePublicKey as _};
    use serde_json::{Value, json};

    use super::*;

    fn principal() -> Principal {
        Principal {
            id: Uuid::new_v4(),
            email: "user@example.com".into(),
            role: Role::Analyst,
            token_version: 3,
        }
    }

    fn service() -> JwtService {
        JwtService::new(&JwtConfig::default()).unwrap()
    }

    /// Claims of a valid access token.
    fn claims() -> Value {
        json!({
            "sub": Uuid::new_v4().to_string(),
            "iss": "hotspot-tracker",
            "aud": "hotspot-tracker-api",
            "iat": now(),
            "exp": now() + 900,
            "email": "user@example.com",
            "roles": ["ANALYST"],
            "ver": 3,
            "typ": "access",
        })
    }

    /// Signs the claims with the key of the service itself.
    fn sign(service: &JwtService, claims: &Value) -> String {
        jsonwebtoken::encode(&Header::new(Algorithm::RS256), claims, &service.encoding).unwrap()
    }

    fn refusal(service: &JwtService, token: &str) -> ErrorCode {
        service.decode(token).unwrap_err().code
    }

    #[test]
    fn issued_token_is_read_back_with_the_agreed_claims() {
        let service = service();
        let principal = principal();
        let token = service.issue(&principal).unwrap();
        assert_eq!(service.decode(&token).unwrap(), principal);

        let body = token.split('.').nth(1).unwrap();
        let sent: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(body).unwrap()).unwrap();
        assert_eq!(sent["sub"], principal.id.to_string());
        assert_eq!(sent["iss"], "hotspot-tracker");
        assert_eq!(sent["aud"], "hotspot-tracker-api");
        assert_eq!(sent["typ"], "access");
        assert_eq!(sent["roles"], json!(["ANALYST"]));
        assert_eq!(sent["ver"], 3);
        assert_eq!(
            sent["exp"].as_u64().unwrap() - sent["iat"].as_u64().unwrap(),
            900
        );
    }

    #[test]
    fn foreign_and_malformed_tokens_are_invalid() {
        let service = service();
        let other = self::service();
        let foreign = other.issue(&principal()).unwrap();
        for token in [foreign.as_str(), "", "   ", "not-a-jwt", "a.b.c"] {
            assert_eq!(
                refusal(&service, token),
                ErrorCode::InvalidToken,
                "{token:?}"
            );
        }
    }

    #[test]
    fn a_token_must_be_signed_with_rs256() {
        let service = service();
        let shared = jsonwebtoken::encode(
            &Header::new(Algorithm::HS256),
            &claims(),
            &EncodingKey::from_secret(&[0; 32]).unwrap(),
        )
        .unwrap();
        let unsigned = format!(
            "{}.{}.",
            URL_SAFE_NO_PAD.encode(r#"{"alg":"none"}"#),
            URL_SAFE_NO_PAD.encode(claims().to_string())
        );
        assert_eq!(refusal(&service, &shared), ErrorCode::InvalidToken);
        assert_eq!(refusal(&service, &unsigned), ErrorCode::InvalidToken);
    }

    #[test]
    fn a_missing_or_wrong_claim_makes_the_token_invalid() {
        let service = service();
        assert!(service.decode(&sign(&service, &claims())).is_ok());

        for name in ["sub", "iss", "aud", "exp", "email", "roles", "ver", "typ"] {
            let mut changed = claims();
            changed.as_object_mut().unwrap().remove(name);
            assert_eq!(
                refusal(&service, &sign(&service, &changed)),
                ErrorCode::InvalidToken,
                "without {name}"
            );
        }
        for (name, value) in [
            ("iss", json!("someone-else")),
            ("aud", json!("another-api")),
            ("typ", json!("refresh")),
            ("typ", json!("id")),
            ("typ", json!("")),
            ("roles", json!([])),
            ("roles", json!(["ROOT"])),
            ("roles", json!(42)),
            ("sub", json!("admin")),
            ("ver", json!("three")),
        ] {
            let mut changed = claims();
            changed[name] = value.clone();
            assert_eq!(
                refusal(&service, &sign(&service, &changed)),
                ErrorCode::InvalidToken,
                "{name} = {value}"
            );
        }
    }

    #[test]
    fn an_expired_token_is_reported_as_expired() {
        let service = service();
        let mut old = claims();
        old["exp"] = json!(now() - 60);
        assert_eq!(
            refusal(&service, &sign(&service, &old)),
            ErrorCode::TokenExpired
        );
    }

    fn pem(label: &str, der: &[u8]) -> String {
        let body: Vec<String> = STANDARD
            .encode(der)
            .as_bytes()
            .chunks(64)
            .map(|line| String::from_utf8_lossy(line).into_owned())
            .collect();
        format!(
            "-----BEGIN {label}-----\r\n{}\r\n-----END {label}-----\r\n",
            body.join("\r\n")
        )
    }

    fn with_keys(private: Option<&str>, public: Option<&str>) -> anyhow::Result<JwtService> {
        JwtService::new(&JwtConfig {
            private_key: private.map(str::to_owned),
            public_key: public.map(str::to_owned),
            ..JwtConfig::default()
        })
    }

    #[test]
    fn a_configured_pair_is_used_with_or_without_the_pem_lines() {
        let key = PrivateKey::new(&mut rand::rng(), RSA_KEY_BITS).unwrap();
        let private = key.to_pkcs8_der().unwrap();
        let public = key.to_public_key().to_public_key_der().unwrap();
        let private_pem = pem("PRIVATE KEY", private.as_bytes());
        let public_pem = pem("PUBLIC KEY", public.as_bytes());

        let first = with_keys(Some(&private_pem), Some(&public_pem)).unwrap();
        let bare = STANDARD.encode(private.as_bytes());
        let second = with_keys(Some(&bare), Some(&STANDARD.encode(public.as_bytes()))).unwrap();
        let principal = principal();
        let token = first.issue(&principal).unwrap();
        assert_eq!(second.decode(&token).unwrap(), principal);
    }

    #[test]
    fn a_half_configured_or_unreadable_pair_stops_the_start() {
        let key = PrivateKey::new(&mut rand::rng(), RSA_KEY_BITS).unwrap();
        let private = pem("PRIVATE KEY", key.to_pkcs8_der().unwrap().as_bytes());
        let public = pem(
            "PUBLIC KEY",
            key.to_public_key().to_public_key_der().unwrap().as_bytes(),
        );
        let message = |result: anyhow::Result<JwtService>| match result {
            Ok(_) => panic!("the service started"),
            Err(error) => error.to_string(),
        };

        let half = message(with_keys(Some(&private), None));
        assert!(half.contains("JWT_PRIVATE_KEY") && half.contains("JWT_PUBLIC_KEY"));
        assert!(with_keys(None, Some(&public)).is_err());
        let broken = pem("PRIVATE KEY", &[1, 2, 3, 4]);
        assert!(message(with_keys(Some(&broken), Some(&public))).contains("JWT_PRIVATE_KEY"));
        let broken = pem("PUBLIC KEY", &[1, 2, 3, 4]);
        assert!(message(with_keys(Some(&private), Some(&broken))).contains("JWT_PUBLIC_KEY"));
    }
}
