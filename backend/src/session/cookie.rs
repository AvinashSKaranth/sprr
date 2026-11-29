use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    XChaCha20Poly1305, XNonce,
};
use chrono::Utc;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::{SessionData, SessionStore};

#[derive(Serialize, Deserialize)]
struct SealedEnvelope {
    exp: i64,
    data: SessionData,
}

/// Stateless AEAD-encrypted cookie session store (iron-session style).
/// Seals `SessionData` + expiration into an authenticated XChaCha20-Poly1305 token.
#[derive(Clone)]
pub struct CookieSessionStore {
    key: [u8; 32],
}

impl CookieSessionStore {
    pub fn new(secret: &str) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(secret.as_bytes());
        let digest = hasher.finalize();
        let mut key = [0u8; 32];
        key.copy_from_slice(&digest);
        Self { key }
    }

    pub fn seal(
        &self,
        data: &SessionData,
        ttl_secs: u64,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        let exp = Utc::now().timestamp() + ttl_secs as i64;
        let envelope = SealedEnvelope {
            exp,
            data: data.clone(),
        };
        let plaintext = serde_json::to_vec(&envelope)?;

        let mut nonce_bytes = [0u8; 24];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce = XNonce::from_slice(&nonce_bytes);

        let cipher = XChaCha20Poly1305::new(&self.key.into());
        let ciphertext = cipher
            .encrypt(nonce, plaintext.as_ref())
            .map_err(|e| format!("Failed to encrypt session cookie: {e}"))?;

        let mut combined = Vec::with_capacity(24 + ciphertext.len());
        combined.extend_from_slice(&nonce_bytes);
        combined.extend_from_slice(&ciphertext);

        Ok(URL_SAFE_NO_PAD.encode(combined))
    }

    pub fn unseal(&self, token: &str) -> Option<SessionData> {
        let raw = URL_SAFE_NO_PAD.decode(token).ok()?;
        if raw.len() <= 24 {
            return None;
        }
        let (nonce_bytes, ciphertext) = raw.split_at(24);
        let cipher = XChaCha20Poly1305::new(&self.key.into());
        let plaintext = cipher
            .decrypt(XNonce::from_slice(nonce_bytes), ciphertext)
            .ok()?;

        let envelope: SealedEnvelope = serde_json::from_slice(&plaintext).ok()?;
        if envelope.exp <= Utc::now().timestamp() {
            return None;
        }
        Some(envelope.data)
    }
}

#[async_trait::async_trait]
impl SessionStore for CookieSessionStore {
    async fn get(
        &self,
        token: &str,
    ) -> Result<Option<SessionData>, Box<dyn std::error::Error + Send + Sync>> {
        Ok(self.unseal(token))
    }

    async fn set(
        &self,
        _token: &str,
        _data: &SessionData,
        _ttl_secs: u64,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        Ok(())
    }

    async fn destroy(
        &self,
        _token: &str,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        Ok(())
    }

    async fn create_session(
        &self,
        data: &SessionData,
        ttl_secs: u64,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        self.seal(data, ttl_secs)
    }

    async fn update_session(
        &self,
        _current_token: &str,
        data: &SessionData,
        ttl_secs: u64,
    ) -> Result<String, Box<dyn std::error::Error + Send + Sync>> {
        self.seal(data, ttl_secs)
    }
}
