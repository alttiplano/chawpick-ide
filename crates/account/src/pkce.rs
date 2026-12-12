//! PKCE (RFC 7636, S256): proves that whoever trades the code is whoever started the sign-in.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};

/// The random values of one attempt, as base64url without padding.
pub struct Pkce {
    /// 32 random bytes. Leaves the app only in the body of the exchange.
    pub verifier: String,
    /// SHA-256 of the verifier. The website keeps it next to the code it issues.
    pub challenge: String,
    /// 16 random bytes the browser must bring back, so a stray request can't end the attempt.
    pub state: String,
}

impl Pkce {
    pub fn new() -> Result<Self, getrandom::Error> {
        let verifier = random::<32>()?;
        Ok(Self {
            challenge: challenge(&verifier),
            state: random::<16>()?,
            verifier,
        })
    }
}

/// `N` random bytes from the operating system.
fn random<const N: usize>() -> Result<String, getrandom::Error> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes)?;
    Ok(encode(&bytes))
}

fn encode(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn challenge(verifier: &str) -> String {
    encode(&Sha256::digest(verifier))
}

#[cfg(test)]
mod tests {
    use super::{Pkce, challenge, encode};

    #[test]
    fn matches_rfc_7636_appendix_b() {
        let octets = [
            116, 24, 223, 180, 151, 153, 224, 37, 79, 250, 96, 125, 216, 173, 187, 186, 22, 212, 37, 77, 105, 214, 191,
            240, 91, 88, 5, 88, 83, 132, 141, 121,
        ];
        let verifier = encode(&octets);
        assert_eq!(verifier, "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk");
        assert_eq!(challenge(&verifier), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
    }

    #[test]
    fn every_attempt_is_new_and_has_the_shape_the_website_expects() {
        let (first, second) = (Pkce::new().unwrap(), Pkce::new().unwrap());
        assert_ne!(first.verifier, second.verifier);
        assert_ne!(first.state, second.state);

        let base64url = |value: &str| {
            value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        };
        for (value, length) in [(&first.verifier, 43), (&first.challenge, 43), (&first.state, 22)] {
            assert_eq!(value.len(), length, "{value}");
            assert!(base64url(value), "{value}");
        }
        assert_eq!(first.challenge, challenge(&first.verifier));
    }
}
