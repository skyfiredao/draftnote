use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use aes_gcm_siv::{Aes256GcmSiv, Nonce as SivNonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use rand::TryRng;

const VERSION: u8 = 0x01;

const NONCE_SIZE: usize = 12;

#[derive(Debug, PartialEq, Eq)]
pub enum SecretError {
    Base64,
    TooShort,
    UnsupportedVersion,
    Crypto,
}

impl std::fmt::Display for SecretError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SecretError::Base64 => write!(f, "secret: invalid base64"),
            SecretError::TooShort => write!(f, "secret: blob too short"),
            SecretError::UnsupportedVersion => write!(f, "secret: unsupported version"),
            SecretError::Crypto => write!(f, "secret: crypto failure"),
        }
    }
}

impl std::error::Error for SecretError {}

fn cipher(key: &[u8; 32]) -> Aes256Gcm {
    Aes256Gcm::new(key.into())
}

pub fn seal_with(key: &[u8; 32], plaintext: &str) -> Result<String, SecretError> {
    if plaintext.is_empty() {
        return Ok(String::new());
    }
    let mut nonce = Nonce::default();
    rand::rngs::SysRng
        .try_fill_bytes(&mut nonce)
        .map_err(|_| SecretError::Crypto)?;
    let ct = cipher(key)
        .encrypt(&nonce, plaintext.as_bytes())
        .map_err(|_| SecretError::Crypto)?;
    let mut buf = Vec::with_capacity(1 + NONCE_SIZE + ct.len());
    buf.push(VERSION);
    buf.extend_from_slice(nonce.as_slice());
    buf.extend_from_slice(&ct);
    Ok(B64.encode(buf))
}

pub fn open_with(key: &[u8; 32], blob: &str) -> Result<String, SecretError> {
    if blob.is_empty() {
        return Ok(String::new());
    }
    let raw = B64.decode(blob).map_err(|_| SecretError::Base64)?;
    if raw.is_empty() {
        return Err(SecretError::TooShort);
    }
    if raw[0] != VERSION {
        return Err(SecretError::UnsupportedVersion);
    }
    if raw.len() < 1 + NONCE_SIZE {
        return Err(SecretError::TooShort);
    }
    let mut nonce = Nonce::default();
    nonce.copy_from_slice(&raw[1..1 + NONCE_SIZE]);
    let ct = &raw[1 + NONCE_SIZE..];
    let pt = cipher(key)
        .decrypt(&nonce, ct)
        .map_err(|_| SecretError::Crypto)?;
    String::from_utf8(pt).map_err(|_| SecretError::Crypto)
}

pub fn seal_segment(key: &[u8; 32], note_id: &str, plaintext: &str) -> Result<String, SecretError> {
    use sha2::{Digest, Sha256};

    let digest =
        Sha256::digest([b"draftnote-segment-v1\0".as_slice(), note_id.as_bytes()].concat());
    let mut nonce = SivNonce::default();
    nonce.copy_from_slice(&digest[..NONCE_SIZE]);
    let aad = segment_aad(note_id);
    let cipher = Aes256GcmSiv::new(key.into());
    let ciphertext = cipher
        .encrypt(
            &nonce,
            aes_gcm_siv::aead::Payload {
                msg: plaintext.as_bytes(),
                aad: &aad,
            },
        )
        .map_err(|_| SecretError::Crypto)?;
    Ok(B64.encode(ciphertext))
}

pub fn open_segment(key: &[u8; 32], note_id: &str, blob: &str) -> Result<String, SecretError> {
    use sha2::{Digest, Sha256};

    let ciphertext = B64.decode(blob).map_err(|_| SecretError::Base64)?;
    if ciphertext.len() < 16 {
        return Err(SecretError::TooShort);
    }
    let digest =
        Sha256::digest([b"draftnote-segment-v1\0".as_slice(), note_id.as_bytes()].concat());
    let mut nonce = SivNonce::default();
    nonce.copy_from_slice(&digest[..NONCE_SIZE]);
    let aad = segment_aad(note_id);
    let cipher = Aes256GcmSiv::new(key.into());
    let plaintext = cipher
        .decrypt(
            &nonce,
            aes_gcm_siv::aead::Payload {
                msg: &ciphertext,
                aad: &aad,
            },
        )
        .map_err(|_| SecretError::Crypto)?;
    String::from_utf8(plaintext).map_err(|_| SecretError::Crypto)
}

fn segment_aad(note_id: &str) -> Vec<u8> {
    let mut aad = Vec::with_capacity(note_id.len() + 24);
    aad.extend_from_slice(b"draftnote-note-segment-v1\0");
    aad.extend_from_slice(&(note_id.len() as u64).to_be_bytes());
    aad.extend_from_slice(note_id.as_bytes());
    aad
}
