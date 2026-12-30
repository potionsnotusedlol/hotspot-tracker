//! Input rules for email addresses and passwords.

use crate::error::{ApiError, ApiResult, ErrorCode};

const EMAIL_MAX_LENGTH: usize = 254;
const LOCAL_MAX_LENGTH: usize = 64;
const LABEL_MAX_LENGTH: usize = 63;
const LOCAL_EXTRA: &str = ".!#$%&'*+/=?^_`{|}~-";

pub const PASSWORD_MIN_LENGTH: usize = 12;
pub const PASSWORD_MAX_LENGTH: usize = 128;

/// Trims surrounding whitespace and checks the length and format of the address.
pub fn email(raw: Option<&str>) -> ApiResult<String> {
    let email = raw.unwrap_or_default().trim_matches(|c: char| c <= ' ');
    if email.len() > EMAIL_MAX_LENGTH || !is_valid_email(email) {
        return Err(ApiError::invalid_field(
            "email",
            "Email is invalid.",
            "must be a valid address of at most 254 characters",
        ));
    }
    Ok(email.to_owned())
}

/// Checks the password length, counted in UTF-16 code units like the web and Android forms do.
pub fn password(raw: Option<String>) -> ApiResult<String> {
    match raw {
        Some(password)
            if (PASSWORD_MIN_LENGTH..=PASSWORD_MAX_LENGTH)
                .contains(&password.encode_utf16().count()) =>
        {
            Ok(password)
        }
        _ => Err(ApiError::new(
            400,
            ErrorCode::ValidationFailed,
            format!(
                "Password must be between {PASSWORD_MIN_LENGTH} and {PASSWORD_MAX_LENGTH} characters."
            ),
        )),
    }
}

fn is_valid_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    if local.is_empty() || local.len() > LOCAL_MAX_LENGTH {
        return false;
    }
    let allowed = |c: char| c.is_ascii_alphanumeric() || LOCAL_EXTRA.contains(c);
    if !local.chars().all(allowed) {
        return false;
    }
    let labels: Vec<&str> = domain.split('.').collect();
    labels.len() >= 2 && labels.iter().all(|label| is_domain_label(label))
}

/// 1 to 63 characters, alphanumeric at both ends, hyphens only in the middle.
fn is_domain_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= LABEL_MAX_LENGTH
        && !label.starts_with('-')
        && !label.ends_with('-')
        && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_ordinary_addresses_and_trims_them() {
        assert_eq!(
            email(Some("  User.Name+tag@Example.co ")).unwrap(),
            "User.Name+tag@Example.co"
        );
    }

    #[test]
    fn rejects_malformed_addresses() {
        for raw in [
            "",
            "plain",
            "no-domain@",
            "@example.com",
            "two@@example.com",
            "a b@example.com",
            "x@.example.com",
            "x@example.",
            "x@example..com",
            "x@example",
            "x@-a.com",
            "x@a-.com",
            "юзер@example.com",
        ] {
            assert!(email(Some(raw)).is_err(), "{raw}");
        }
        assert!(email(None).is_err());
        assert!(email(Some(&format!("{}@example.com", "a".repeat(65)))).is_err());
    }

    #[test]
    fn part_and_address_length_bounds_are_inclusive() {
        let accepted = |raw: String| email(Some(&raw)).is_ok();
        let label = |length| "d".repeat(length);
        assert!(accepted(format!("{}@example.com", "a".repeat(64))));
        assert!(accepted(format!("a@{}.com", label(63))));
        assert!(!accepted(format!("a@{}.com", label(64))));
        assert!(accepted(format!("a@{}com", "b.".repeat(100))));
        // 64 + 1 + 189 = 254 characters.
        let longest = format!("{}@{}{}", "a".repeat(64), "d.".repeat(93), "com");
        assert_eq!(longest.len(), 254);
        assert!(accepted(longest.clone()));
        assert!(!accepted(format!("{longest}m")));
    }

    #[test]
    fn password_length_bounds_are_inclusive() {
        for length in [12, 128] {
            assert!(password(Some("a".repeat(length))).is_ok());
        }
        for length in [11, 129] {
            assert!(password(Some("a".repeat(length))).is_err());
        }
        assert!(password(None).is_err());
    }
}
