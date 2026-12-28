//! TOTP (RFC 6238) secrets encrypted at rest + hashed one-time recovery codes.
use std::collections::HashMap;

use dbmr::core::{decrypt, encrypt};
use sha2::{Digest, Sha256};
use totp_rs::{Algorithm, Secret, TOTP};

use crate::util::{ct_eq, random_token, sha256_hex};

pub const ISSUER: &str = "SPRR";
pub const RECOVERY_CODES: usize = 10;

/// AES-256-GCM key for secrets at rest (dbmr envelope format `enc:v1:`).
#[derive(Clone)]
pub struct SecretBox {
    key: [u8; 32],
}

impl SecretBox {
    pub fn from_secret(secret: &str) -> Self {
        let mut key = [0u8; 32];
        key.copy_from_slice(&Sha256::digest(secret.as_bytes()));
        Self { key }
    }
    pub fn seal(&self, plain: &str, context: &str) -> Result<String, String> {
        encrypt(plain, &self.key, 1, context).map_err(|e| e.message().to_string())
    }
    pub fn open(&self, sealed: &str, context: &str) -> Result<String, String> {
        decrypt(sealed, &HashMap::from([(1, self.key)]), context).map_err(|e| e.message().to_string())
    }
}

pub fn new_secret() -> String {
    match Secret::generate_secret().to_encoded() {
        Secret::Encoded(s) => s,
        Secret::Raw(_) => unreachable!("to_encoded returns Encoded"),
    }
}

fn totp(secret_b32: &str, account: &str) -> Result<TOTP, String> {
    let bytes = Secret::Encoded(secret_b32.to_string())
        .to_bytes()
        .map_err(|e| format!("bad TOTP secret: {e:?}"))?;
    TOTP::new(Algorithm::SHA1, 6, 1, 30, bytes, Some(ISSUER.to_string()), account.to_string())
        .map_err(|e| format!("bad TOTP config: {e:?}"))
}

pub fn otpauth_url(secret_b32: &str, account: &str) -> Result<String, String> {
    Ok(totp(secret_b32, account)?.get_url())
}

/// Accepts the current 30 s step ±1.
// ponytail: no replay guard inside the window; store the last used step if that matters.
pub fn check(secret_b32: &str, account: &str, code: &str) -> bool {
    let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
    totp(secret_b32, account)
        .and_then(|t| t.check_current(&code).map_err(|e| e.to_string()))
        .unwrap_or(false)
}

#[cfg(test)]
pub fn current(secret_b32: &str, account: &str) -> String {
    totp(secret_b32, account).unwrap().generate_current().unwrap()
}

/// Fresh codes (shown once) and their hashes (stored).
pub fn recovery_codes() -> (Vec<String>, Vec<String>) {
    let codes: Vec<String> = (0..RECOVERY_CODES)
        .map(|_| random_token(8).replace(['-', '_'], "x")[..10].to_lowercase())
        .collect();
    let hashes = codes.iter().map(|c| sha256_hex(c)).collect();
    (codes, hashes)
}

/// Removes `code` from the stored hash list if present.
pub fn use_recovery_code(hashes: &mut Vec<String>, code: &str) -> bool {
    let h = sha256_hex(&code.trim().to_lowercase());
    match hashes.iter().position(|x| ct_eq(x, &h)) {
        Some(i) => {
            hashes.remove(i);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totp_round_trip_and_sealing() {
        let s = new_secret();
        assert!(check(&s, "a@b.co", &current(&s, "a@b.co")));
        assert!(!check(&s, "a@b.co", "000000x"));
        let b = SecretBox::from_secret("k");
        let sealed = b.seal(&s, "users.totp_secret").unwrap();
        assert_eq!(b.open(&sealed, "users.totp_secret").unwrap(), s);
        assert!(b.open(&sealed, "auth_providers.client_secret_enc").is_err());
    }

    #[test]
    fn recovery_codes_single_use() {
        let (codes, mut hashes) = recovery_codes();
        assert_eq!(codes.len(), RECOVERY_CODES);
        assert!(use_recovery_code(&mut hashes, &codes[0]));
        assert!(!use_recovery_code(&mut hashes, &codes[0]));
    }
}
