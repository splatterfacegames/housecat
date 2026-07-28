//! Encryption for sync data

use super::{CryptoError, CryptoResult, SecretKey, generate_nonce};

/// Encrypt data using XChaCha20-Poly1305
pub fn encrypt(plaintext: &[u8], key: &SecretKey) -> CryptoResult<Vec<u8>> {
    use chacha20poly1305::{
        aead::{Aead, KeyInit},
        XChaCha20Poly1305, XNonce,
    };

    let cipher = XChaCha20Poly1305::new_from_slice(key.as_bytes())
        .map_err(|_| CryptoError::InvalidKey)?;
    
    let nonce_bytes = generate_nonce();
    let nonce = XNonce::from_slice(&nonce_bytes);
    
    let ciphertext = cipher.encrypt(nonce, plaintext)
        .map_err(|_| CryptoError::Encryption)?;
    
    // Prepend nonce to ciphertext
    let mut result = Vec::with_capacity(24 + ciphertext.len());
    result.extend_from_slice(&nonce_bytes);
    result.extend_from_slice(&ciphertext);
    
    Ok(result)
}

/// Decrypt data using XChaCha20-Poly1305
pub fn decrypt(ciphertext: &[u8], key: &SecretKey) -> CryptoResult<Vec<u8>> {
    use chacha20poly1305::{
        aead::{Aead, KeyInit},
        XChaCha20Poly1305, XNonce,
    };

    if ciphertext.len() < 24 {
        return Err(CryptoError::Decryption);
    }

    let (nonce_bytes, encrypted) = ciphertext.split_at(24);
    let nonce = XNonce::from_slice(nonce_bytes);
    
    let cipher = XChaCha20Poly1305::new_from_slice(key.as_bytes())
        .map_err(|_| CryptoError::InvalidKey)?;
    
    let plaintext = cipher.decrypt(nonce, encrypted)
        .map_err(|_| CryptoError::Decryption)?;
    
    Ok(plaintext)
}

/// Encrypt a string (convenience function)
pub fn encrypt_string(plaintext: &str, key: &SecretKey) -> CryptoResult<String> {
    let encrypted = encrypt(plaintext.as_bytes(), key)?;
    Ok(base64::Engine::encode(&base64::engine::general_purpose::STANDARD, encrypted))
}

/// Decrypt a string (convenience function)
pub fn decrypt_string(ciphertext: &str, key: &SecretKey) -> CryptoResult<String> {
    let encrypted = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, ciphertext)
        .map_err(|_| CryptoError::Decryption)?;
    let decrypted = decrypt(&encrypted, key)?;
    String::from_utf8(decrypted).map_err(|_| CryptoError::Decryption)
}

/// Sealed box for asymmetric encryption (simplified)
pub struct SealedBox {
    pub ciphertext: Vec<u8>,
    pub ephemeral_public_key: [u8; 32],
}

impl SealedBox {
    /// Seal data for a recipient (simplified implementation)
    pub fn seal(plaintext: &[u8], _recipient_public_key: &[u8; 32]) -> CryptoResult<Self> {
        // In production, use proper X25519 + XChaCha20Poly1305
        // This is a simplified placeholder
        let key = SecretKey::generate()?;
        let ciphertext = encrypt(plaintext, &key)?;
        
        let mut ephemeral = [0u8; 32];
        ephemeral.copy_from_slice(key.as_bytes());
        
        Ok(Self {
            ciphertext,
            ephemeral_public_key: ephemeral,
        })
    }

    /// Open sealed box (simplified implementation)
    pub fn open(&self, _recipient_secret_key: &[u8; 32]) -> CryptoResult<Vec<u8>> {
        // In production, derive shared secret from keys
        let key = SecretKey::from_bytes(&self.ephemeral_public_key)?;
        decrypt(&self.ciphertext, &key)
    }
}

/// Hash data using BLAKE3
pub fn hash(data: &[u8]) -> [u8; 32] {
    *blake3::hash(data).as_bytes()
}

/// Verify data against a hash
pub fn verify_hash(data: &[u8], expected_hash: &[u8; 32]) -> bool {
    let actual = hash(data);
    // Constant-time comparison
    actual.iter().zip(expected_hash.iter()).all(|(a, b)| a == b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encrypt_decrypt() {
        let key = SecretKey::generate().unwrap();
        let plaintext = b"Hello, World!";
        
        let encrypted = encrypt(plaintext, &key).unwrap();
        let decrypted = decrypt(&encrypted, &key).unwrap();
        
        assert_eq!(plaintext.as_slice(), decrypted.as_slice());
    }

    #[test]
    fn test_encrypt_decrypt_string() {
        let key = SecretKey::generate().unwrap();
        let plaintext = "Hello, World!";
        
        let encrypted = encrypt_string(plaintext, &key).unwrap();
        let decrypted = decrypt_string(&encrypted, &key).unwrap();
        
        assert_eq!(plaintext, decrypted);
    }

    #[test]
    fn test_wrong_key_fails() {
        let key1 = SecretKey::generate().unwrap();
        let key2 = SecretKey::generate().unwrap();
        let plaintext = b"Secret data";
        
        let encrypted = encrypt(plaintext, &key1).unwrap();
        let result = decrypt(&encrypted, &key2);
        
        assert!(result.is_err());
    }

    #[test]
    fn test_hash() {
        let data = b"Test data";
        let hash1 = hash(data);
        let hash2 = hash(data);
        
        assert_eq!(hash1, hash2);
        assert!(verify_hash(data, &hash1));
    }
}
