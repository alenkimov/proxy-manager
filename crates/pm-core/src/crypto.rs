use aes_gcm::{
    Aes256Gcm, Key, Nonce,
    aead::{Aead, KeyInit},
};
use anyhow::{Context, Result, bail};
use base64::{
    Engine as _, engine::general_purpose::STANDARD as B64, engine::general_purpose::URL_SAFE_NO_PAD,
};
use rand::RngCore;
use std::fs;
use std::path::Path;
use subtle::ConstantTimeEq;

const NONCE_LEN: usize = 12;

#[derive(Clone)]
pub struct SecretVault {
    key: [u8; 32],
}

impl std::fmt::Debug for SecretVault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretVault([REDACTED])")
    }
}

impl SecretVault {
    pub fn from_bytes(key: [u8; 32]) -> Self {
        Self { key }
    }

    /// Loads master key from `PM_MASTER_KEY` env var (64-char hex or 32-byte base64),
    /// or loads/creates `<data_dir>/master.key` with restricted permissions.
    pub fn load_or_init(data_dir: &Path) -> Result<Self> {
        if let Ok(raw) = std::env::var("PM_MASTER_KEY") {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                return Ok(Self::from_bytes(parse_master_key(trimmed)?));
            }
        }

        fs::create_dir_all(data_dir)
            .with_context(|| format!("failed to create data dir {}", data_dir.display()))?;
        let key_path = data_dir.join("master.key");
        if key_path.exists() {
            let content = fs::read_to_string(&key_path)
                .with_context(|| format!("failed to read {}", key_path.display()))?;
            return Ok(Self::from_bytes(parse_master_key(content.trim())?));
        }

        let mut key = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut key);
        let encoded = hex::encode(key);
        fs::write(&key_path, &encoded)
            .with_context(|| format!("failed to write {}", key_path.display()))?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = fs::Permissions::from_mode(0o600);
            let _ = fs::set_permissions(&key_path, perms);
        }

        Ok(Self::from_bytes(key))
    }

    pub fn encrypt(&self, plaintext: &str) -> Result<String> {
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.key));
        let mut nonce_bytes = [0u8; NONCE_LEN];
        rand::thread_rng().fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ciphertext = cipher
            .encrypt(nonce, plaintext.as_bytes())
            .map_err(|_| anyhow::anyhow!("AES-256-GCM encryption failed"))?;
        let mut out = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ciphertext);
        Ok(B64.encode(out))
    }

    pub fn decrypt(&self, encoded: &str) -> Result<String> {
        let raw = B64
            .decode(encoded.trim())
            .context("invalid base64 ciphertext")?;
        if raw.len() <= NONCE_LEN {
            bail!("ciphertext too short");
        }
        let (nonce_bytes, ciphertext) = raw.split_at(NONCE_LEN);
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&self.key));
        let plaintext = cipher
            .decrypt(Nonce::from_slice(nonce_bytes), ciphertext)
            .map_err(|_| {
                anyhow::anyhow!(
                    "AES-256-GCM decryption failed (wrong master key or corrupted data)"
                )
            })?;
        String::from_utf8(plaintext).context("decrypted secret is not valid UTF-8")
    }
}

fn parse_master_key(raw: &str) -> Result<[u8; 32]> {
    if raw.len() == 64
        && let Ok(bytes) = hex::decode(raw)
        && bytes.len() == 32
    {
        let mut arr = [0u8; 32];
        arr.copy_from_slice(&bytes);
        return Ok(arr);
    }
    if let Ok(bytes) = B64.decode(raw)
        && bytes.len() == 32
    {
        let mut arr = [0u8; 32];
        arr.copy_from_slice(&bytes);
        return Ok(arr);
    }
    bail!("PM_MASTER_KEY must be 64 hex chars or 32-byte base64")
}

/// Generates a URL-safe, RFC 7617-safe random slot token (no `:` or special chars).
pub fn generate_slot_token() -> String {
    let mut bytes = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut bytes);
    format!("pmt_{}", URL_SAFE_NO_PAD.encode(bytes))
}

pub fn hash_token_bytes(token: &str) -> [u8; 32] {
    *blake3::hash(token.as_bytes()).as_bytes()
}

pub fn hash_token_hex(token: &str) -> String {
    blake3::hash(token.as_bytes()).to_hex().to_string()
}

pub fn verify_token_constant_time(token: &str, expected_hash: &[u8; 32]) -> bool {
    let actual = hash_token_bytes(token);
    actual.ct_eq(expected_hash).into()
}

pub fn decode_hash_hex(hex_str: &str) -> Option<[u8; 32]> {
    let bytes = hex::decode(hex_str).ok()?;
    if bytes.len() != 32 {
        return None;
    }
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&bytes);
    Some(arr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_encryption_and_token_verification() {
        let vault = SecretVault::from_bytes([7u8; 32]);
        let enc = vault.encrypt("super_secret_proxy_pass!").unwrap();
        assert_ne!(enc, "super_secret_proxy_pass!");
        assert_eq!(vault.decrypt(&enc).unwrap(), "super_secret_proxy_pass!");

        let tok = generate_slot_token();
        assert!(!tok.contains(':'));
        let h = hash_token_bytes(&tok);
        assert!(verify_token_constant_time(&tok, &h));
        assert!(!verify_token_constant_time("wrong_token", &h));
    }
}
