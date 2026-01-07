//! Key management for encryption

use thiserror::Error;

#[derive(Error, Debug)]
pub enum CryptoError {
    #[error("Key generation failed")]
    KeyGeneration,
    
    #[error("Encryption failed")]
    Encryption,
    
    #[error("Decryption failed")]
    Decryption,
    
    #[error("Invalid key")]
    InvalidKey,
    
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

pub type CryptoResult<T> = Result<T, CryptoError>;

/// Secret key for symmetric encryption (32 bytes for XChaCha20-Poly1305)
#[derive(Clone)]
pub struct SecretKey([u8; 32]);

impl SecretKey {
    /// Generate a new random key
    pub fn generate() -> CryptoResult<Self> {
        use rand::RngCore;
        let mut key = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut key);
        Ok(Self(key))
    }

    /// Create from bytes
    pub fn from_bytes(bytes: &[u8]) -> CryptoResult<Self> {
        if bytes.len() != 32 {
            return Err(CryptoError::InvalidKey);
        }
        let mut key = [0u8; 32];
        key.copy_from_slice(bytes);
        Ok(Self(key))
    }

    /// Get as bytes
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Derive a key from a password using Argon2
    pub fn derive_from_password(password: &str, salt: &[u8]) -> CryptoResult<Self> {
        use argon2::{Argon2, password_hash::PasswordHasher};
        
        // Use Argon2id for key derivation
        let argon2 = Argon2::default();
        
        // Simple key derivation (in production, use proper salt handling)
        let mut key = [0u8; 32];
        argon2.hash_password_into(password.as_bytes(), salt, &mut key)
            .map_err(|_| CryptoError::KeyGeneration)?;
        
        Ok(Self(key))
    }
}

impl Drop for SecretKey {
    fn drop(&mut self) {
        // Zero out key on drop
        self.0.iter_mut().for_each(|b| *b = 0);
    }
}

/// Key pair for asymmetric encryption
pub struct KeyPair {
    pub public_key: [u8; 32],
    pub secret_key: [u8; 32],
}

impl KeyPair {
    /// Generate a new key pair
    pub fn generate() -> CryptoResult<Self> {
        use rand::RngCore;
        let mut secret_key = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut secret_key);
        
        // In a real implementation, derive public key from secret
        // For now, just generate another random key (placeholder)
        let mut public_key = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut public_key);
        
        Ok(Self {
            public_key,
            secret_key,
        })
    }
}

impl Drop for KeyPair {
    fn drop(&mut self) {
        self.secret_key.iter_mut().for_each(|b| *b = 0);
    }
}

/// Derive a key ID (fingerprint) from a public key
pub fn key_id(public_key: &[u8]) -> String {
    use sha2::{Sha256, Digest};
    let mut hasher = Sha256::new();
    hasher.update(public_key);
    let result = hasher.finalize();
    hex::encode(&result[..8])
}

/// Generate a random nonce
pub fn generate_nonce() -> [u8; 24] {
    use rand::RngCore;
    let mut nonce = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut nonce);
    nonce
}

/// Generate a random salt
pub fn generate_salt() -> [u8; 16] {
    use rand::RngCore;
    let mut salt = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt);
    salt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_key_generation() {
        let key = SecretKey::generate().unwrap();
        assert_eq!(key.as_bytes().len(), 32);
    }

    #[test]
    fn test_key_pair_generation() {
        let pair = KeyPair::generate().unwrap();
        assert_eq!(pair.public_key.len(), 32);
        assert_eq!(pair.secret_key.len(), 32);
    }

    #[test]
    fn test_key_id() {
        let pair = KeyPair::generate().unwrap();
        let id = key_id(&pair.public_key);
        assert_eq!(id.len(), 16); // 8 bytes hex encoded
    }
}
