//! The website's desktop routes: trading the code for a session, and ending that session.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use ureq::http::Response;

use crate::{Error, Session};

/// The longest one request may take, so a dead connection can't hold a thread forever.
const TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Serialize)]
struct CodeGrant<'a> {
    grant_type: &'static str,
    code: &'a str,
    code_verifier: &'a str,
}

/// The parts of the website's session that this phase uses. Serde skips the rest.
#[derive(Deserialize)]
struct Granted {
    access_token: String,
    user: GrantedUser,
}

#[derive(Deserialize)]
struct GrantedUser {
    username: String,
}

#[derive(Deserialize)]
struct Refusal {
    error: String,
}

/// `POST /api/v1/auth/token`: the code from the browser plus the verifier only this app knows.
pub fn exchange(origin: &str, code: &str, verifier: &str) -> Result<Session, Error> {
    let mut response = agent()
        .post(format!("{origin}/api/v1/auth/token"))
        .send_json(CodeGrant {
            grant_type: "authorization_code",
            code,
            code_verifier: verifier,
        })
        .map_err(|_| Error::Network)?;
    check(&mut response)?;

    let granted: Granted = response.body_mut().read_json().map_err(|_| Error::Unexpected)?;
    // The username ends up in a URL: accept only the shape the website's database allows.
    if !is_username(&granted.user.username) {
        return Err(Error::Unexpected);
    }
    Ok(Session {
        origin: origin.to_owned(),
        username: granted.user.username,
        access_token: granted.access_token,
    })
}

/// `POST /api/v1/auth/logout`: ends this app's session only. The browser stays signed in.
pub fn logout(origin: &str, access_token: &str) -> Result<(), Error> {
    let mut response = agent()
        .post(format!("{origin}/api/v1/auth/logout"))
        .header("Authorization", format!("Bearer {access_token}"))
        .send_empty()
        .map_err(|_| Error::Network)?;
    check(&mut response)
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        // Refusals carry a JSON `error` that says what to do next, so read them like any answer.
        .http_status_as_error(false)
        .timeout_global(Some(TIMEOUT))
        .build()
        .into()
}

/// `Err` unless the website answered 200.
fn check(response: &mut Response<ureq::Body>) -> Result<(), Error> {
    let status = response.status().as_u16();
    if status == 200 {
        return Ok(());
    }
    let refusal = response.body_mut().read_json::<Refusal>().ok();
    Err(error_for(
        status,
        refusal.as_ref().map(|refusal| refusal.error.as_str()),
    ))
}

/// The website's refusals, as listed in its desktop routes.
fn error_for(status: u16, error: Option<&str>) -> Error {
    match (status, error) {
        (400, Some("invalid_grant")) => Error::Rejected,
        (429 | 500.., _) => Error::Unavailable,
        _ => Error::Unexpected,
    }
}

/// `^[a-z0-9_]{1,16}$`, like the `profiles_username_shape` check in the website's database.
fn is_username(name: &str) -> bool {
    (1..=16).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::{error_for, exchange, logout};
    use crate::Error;
    use crate::test_support::{closed_origin, fake_web};

    #[test]
    fn refusals_follow_the_websites_table() {
        assert_eq!(error_for(400, Some("invalid_grant")), Error::Rejected);
        assert_eq!(error_for(503, Some("temporarily_unavailable")), Error::Unavailable);
        assert_eq!(error_for(502, None), Error::Unavailable);
        assert_eq!(error_for(429, None), Error::Unavailable);
        assert_eq!(error_for(400, Some("invalid_request")), Error::Unexpected);
        assert_eq!(error_for(401, Some("invalid_token")), Error::Unexpected);
        assert_eq!(error_for(404, None), Error::Unexpected);
    }

    #[test]
    fn refuses_answers_it_cannot_trust() {
        for body in [
            r#"{"access_token":"a","user":{"id":"u","username":"../admin"}}"#,
            r#"{"access_token":"a","user":{"id":"u","username":"Zorin"}}"#,
            r#"{"access_token":"a"}"#,
            "<html>Not JSON</html>",
        ] {
            let (origin, web) = fake_web("200 OK", body);
            assert_eq!(exchange(&origin, "c", "v").unwrap_err(), Error::Unexpected, "{body}");
            web.join().unwrap();
        }
    }

    #[test]
    fn an_unreachable_website_is_a_network_error() {
        assert_eq!(exchange(&closed_origin(), "c", "v").unwrap_err(), Error::Network);
        assert_eq!(logout(&closed_origin(), "t"), Err(Error::Network));
    }

    #[test]
    fn logout_sends_the_token_as_a_bearer() {
        let (origin, web) = fake_web("200 OK", r#"{"ok":true}"#);
        assert_eq!(logout(&origin, "the-token"), Ok(()));

        let request = web.join().unwrap();
        assert!(
            request.starts_with("POST /api/v1/auth/logout HTTP/1.1\r\n"),
            "{request}"
        );
        assert!(
            request
                .to_ascii_lowercase()
                .contains("\r\nauthorization: bearer the-token\r\n"),
            "{request}"
        );
    }
}
