//! The owner token: the app starts its brain with `FREEFALL_OWNER_TOKEN`, and
//! every session proves it (HMAC-SHA256, a fresh nonce each time), so that
//! brain serves only this app and accepts its drive consent. The token never
//! leaves this process except in the brain's environment.

use hmac::{Hmac, Mac};
use sha2::Sha256;

const APP_ROLE: &[u8] = b"freefall owner app\n";
const BRAIN_ROLE: &[u8] = b"freefall owner brain\n";

fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).expect("the OS random source");
    hex(&buf)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A new token: 64 hex characters (the brain wants at least 32).
pub fn new_token() -> String {
    random_hex(32)
}

fn proof(token: &str, role: &[u8], nonce: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(token.as_bytes()).expect("HMAC takes any key length");
    mac.update(role);
    mac.update(nonce.as_bytes());
    hex(&mac.finalize().into_bytes())
}

/// `(owner_nonce, owner_proof)` for one `session.create`.
pub fn session_proof(token: &str) -> (String, String) {
    let nonce = random_hex(24); // 48 alphanumeric characters
    let p = proof(token, APP_ROLE, &nonce);
    (nonce, p)
}

/// What a genuine brain answers for `nonce` (not checked yet by the session).
pub fn brain_proof(token: &str, nonce: &str) -> String {
    proof(token, BRAIN_ROLE, nonce)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_python_brain() {
        // python3 -c "import hmac,hashlib;print(hmac.new(b'k'*32,
        //   b'freefall owner app\n'+b'n'*32, hashlib.sha256).hexdigest())"
        let token = "k".repeat(32);
        let nonce = "n".repeat(32);
        assert_eq!(
            proof(&token, APP_ROLE, &nonce),
            "3890ee4c32465ed50628986a4f559e53dcce93894c371aa25e5736ab29614326"
        );
        assert_ne!(proof(&token, APP_ROLE, &nonce), brain_proof(&token, &nonce));
    }

    #[test]
    fn tokens_and_nonces_fit_the_brain() {
        let t = new_token();
        assert_eq!(t.len(), 64);
        let (nonce, p) = session_proof(&t);
        assert!(nonce.len() >= 32 && nonce.len() <= 128 && nonce.chars().all(|c| c.is_ascii_alphanumeric()));
        assert_eq!(p.len(), 64);
        assert_ne!(session_proof(&t).0, nonce, "a fresh nonce every session");
    }
}
