use std::time::Duration;

use serde::{Deserialize, Serialize};
use ureq::http::Response;

use crate::Error;

const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_RESPONSE: u64 = 64 * 1024;

/// Each grant rotates the refresh token.
#[derive(Deserialize)]
pub(super) struct Grant {
    pub access_token: String,
    pub refresh_token: String,
    /// Access token expiry in Unix seconds.
    pub expires_at: u64,
    pub user: User,
}

#[derive(Clone, Deserialize, PartialEq, Eq)]
pub(super) struct User {
    pub id: String,
    pub username: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub login_provider: Option<String>,
}

#[derive(Serialize)]
#[serde(tag = "grant_type", rename_all = "snake_case")]
enum TokenRequest<'a> {
    AuthorizationCode { code: &'a str, code_verifier: &'a str },
    RefreshToken { refresh_token: &'a str },
}

#[derive(Deserialize)]
struct Refusal {
    error: String,
}

// ----------------------------- MARK: Session requests

pub(super) fn exchange(origin: &str, code: &str, verifier: &str) -> Result<Grant, Error> {
    token(
        origin,
        &TokenRequest::AuthorizationCode {
            code,
            code_verifier: verifier,
        },
    )
}

pub(super) fn refresh(origin: &str, refresh_token: &str) -> Result<Grant, Error> {
    token(origin, &TokenRequest::RefreshToken { refresh_token })
}

/// Ends the desktop session while leaving the browser signed in.
pub(super) fn logout(origin: &str, access_token: &str) -> Result<(), Error> {
    let mut response = agent()
        .post(format!("{origin}/api/v1/auth/logout"))
        .header("Authorization", format!("Bearer {access_token}"))
        .send_empty()
        .map_err(|_| Error::Network)?;
    check(&mut response)
}

fn token(origin: &str, request: &TokenRequest) -> Result<Grant, Error> {
    let mut response = agent()
        .post(format!("{origin}/api/v1/auth/token"))
        .send_json(request)
        .map_err(|_| Error::Network)?;
    check(&mut response)?;

    let grant: Grant = response
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE)
        .read_json()
        .map_err(|_| Error::Unexpected)?;
    // The username becomes a URL path segment.
    if !is_username(&grant.user.username)
        || grant.user.id.is_empty()
        || grant.access_token.is_empty()
        || grant.refresh_token.is_empty()
    {
        return Err(Error::Unexpected);
    }
    Ok(grant)
}

pub(super) fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .max_redirects(0)
        // Keep error responses available so we can distinguish a rejected grant from a transient failure.
        .http_status_as_error(false)
        .timeout_global(Some(TIMEOUT))
        .build()
        .into()
}

// ----------------------------- MARK: Response validation

fn check(response: &mut Response<ureq::Body>) -> Result<(), Error> {
    let status = response.status().as_u16();
    if status == 200 {
        return Ok(());
    }
    let refusal = response
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE)
        .read_json::<Refusal>()
        .ok();
    Err(error_for(
        status,
        refusal.as_ref().map(|refusal| refusal.error.as_str()),
    ))
}

fn error_for(status: u16, error: Option<&str>) -> Error {
    match (status, error) {
        (400, Some("invalid_grant")) | (401, _) => Error::Rejected,
        (429 | 500.., _) => Error::Unavailable,
        _ => Error::Unexpected,
    }
}

// Match the website's profiles_username_shape constraint.
fn is_username(name: &str) -> bool {
    (1..=16).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::{error_for, exchange, logout, refresh};
    use crate::Error;
    use crate::test_support::{body, closed_origin, fake_web};

    #[test]
    fn refusals_follow_the_websites_table() {
        assert_eq!(error_for(400, Some("invalid_grant")), Error::Rejected);
        assert_eq!(error_for(401, Some("invalid_token")), Error::Rejected);
        assert_eq!(error_for(503, Some("temporarily_unavailable")), Error::Unavailable);
        assert_eq!(error_for(502, None), Error::Unavailable);
        assert_eq!(error_for(429, None), Error::Unavailable);
        assert_eq!(error_for(400, Some("invalid_request")), Error::Unexpected);
        assert_eq!(error_for(404, None), Error::Unexpected);
    }

    #[test]
    fn refresh_trades_the_refresh_token_for_a_new_session() {
        let answer =
            r#"{"access_token":"a2","refresh_token":"r2","expires_at":99,"user":{"id":"u","username":"zorin"}}"#;
        let (origin, web) = fake_web(&[("200 OK", answer)]);
        let grant = refresh(&origin, "r1").unwrap();
        assert_eq!(
            (grant.access_token.as_str(), grant.refresh_token.as_str()),
            ("a2", "r2")
        );
        assert_eq!((grant.expires_at, grant.user.username.as_str()), (99, "zorin"));

        let requests = web.join().unwrap();
        assert!(
            requests[0].starts_with("POST /api/v1/auth/token HTTP/1.1\r\n"),
            "{requests:?}"
        );
        assert_eq!(
            body(&requests[0]),
            r#"{"grant_type":"refresh_token","refresh_token":"r1"}"#
        );
    }

    #[test]
    fn refuses_answers_it_cannot_trust() {
        for answer in [
            r#"{"access_token":"","refresh_token":"r","expires_at":1,"user":{"id":"u","username":"zorin"}}"#,
            r#"{"access_token":"a","refresh_token":"","expires_at":1,"user":{"id":"u","username":"zorin"}}"#,
            r#"{"access_token":"a","refresh_token":"r","expires_at":1,"user":{"id":"","username":"zorin"}}"#,
            r#"{"access_token":"a","refresh_token":"r","expires_at":1,"user":{"id":"u","username":"../admin"}}"#,
            r#"{"access_token":"a","refresh_token":"r","expires_at":1,"user":{"id":"u","username":"Zorin"}}"#,
            r#"{"access_token":"a","refresh_token":"r","user":{"id":"u","username":"zorin"}}"#,
            r#"{"access_token":"a","refresh_token":"r","expires_at":1,"user":{"username":"zorin"}}"#,
            "<html>Not JSON</html>",
        ] {
            let (origin, web) = fake_web(&[("200 OK", answer)]);
            assert_eq!(exchange(&origin, "c", "v").err(), Some(Error::Unexpected), "{answer}");
            web.join().unwrap();
        }
    }

    #[test]
    fn rejects_oversized_grants() {
        let answer = format!(
            r#"{{"access_token":"{}","refresh_token":"r","expires_at":1,"user":{{"id":"u","username":"test"}}}}"#,
            "a".repeat(super::MAX_RESPONSE as usize)
        );
        let (origin, web) = fake_web(&[("200 OK", &answer)]);
        assert_eq!(refresh(&origin, "r").err(), Some(Error::Unexpected));
        web.join().unwrap();
    }

    #[test]
    fn an_unreachable_website_is_a_network_error() {
        assert_eq!(exchange(&closed_origin(), "c", "v").err(), Some(Error::Network));
        assert_eq!(refresh(&closed_origin(), "r").err(), Some(Error::Network));
        assert_eq!(logout(&closed_origin(), "t"), Err(Error::Network));
    }

    #[test]
    fn logout_sends_the_token_as_a_bearer() {
        let (origin, web) = fake_web(&[("200 OK", r#"{"ok":true}"#)]);
        assert_eq!(logout(&origin, "the-token"), Ok(()));

        let requests = web.join().unwrap();
        assert!(
            requests[0].starts_with("POST /api/v1/auth/logout HTTP/1.1\r\n"),
            "{requests:?}"
        );
        assert!(
            requests[0]
                .to_ascii_lowercase()
                .contains("\r\nauthorization: bearer the-token\r\n"),
            "{requests:?}"
        );
    }
}
