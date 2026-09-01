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
        use argon2::Argon2;
        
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

/// Generate a random nonce
pub fn generate_nonce() -> [u8; 24] {
    use rand::RngCore;
    let mut nonce = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut nonce);
    nonce
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_key_generation() {
        let key = SecretKey::generate().unwrap();
        assert_eq!(key.as_bytes().len(), 32);
    }

}
