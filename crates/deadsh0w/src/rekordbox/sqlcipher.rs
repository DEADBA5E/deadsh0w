//! SQLCipher 4's page format, read with pure Rust — std only.
//!
//! A database is a run of 4096-byte pages. Each page ends in an 80-byte
//! reserve: a 16-byte IV then a 64-byte HMAC-SHA512; the rest is
//! AES-256-CBC (no padding) under that IV. The HMAC covers the ciphertext
//! and IV, then the page number as four little-endian bytes. Page 1 opens
//! with the 16-byte KDF salt in place of SQLite's own header.
//!
//! Keys: PBKDF2-HMAC-SHA512 of the passphrase over the salt, 256,000
//! rounds; the HMAC key is PBKDF2-HMAC-SHA512 of that key over the salt
//! XOR 0x3a, 2 rounds.

use crate::rekordbox::aes;
use crate::rekordbox::sha512;
use crate::rekordbox::{Error, Result};

pub const PAGE_SIZE: usize = 4096;
pub const IV_SIZE: usize = 16;
pub const HMAC_SIZE: usize = 64;
pub const RESERVE: usize = IV_SIZE + HMAC_SIZE;
pub const SALT_SIZE: usize = 16;
pub const KDF_ITERATIONS: u32 = 256_000;

/// `SQLite format 3\0` — what SQLite puts at the front of a page 1.
const HEADER: [u8; SALT_SIZE] = *b"SQLite format 3\0";

/// The keys a salt and passphrase derive to: one for the page cipher, one
/// for its HMAC.
#[derive(Clone)]
pub struct Keys {
    pub cipher: [u8; 32],
    pub mac: [u8; 32],
}

/// Derive the cipher and HMAC keys from a passphrase and the file's salt.
pub fn keys(passphrase: &str, salt: &[u8; SALT_SIZE]) -> Keys {
    let cipher = sha512::pbkdf2_sha512_32(passphrase.as_bytes(), salt, KDF_ITERATIONS);
    let mut mac_salt = [0u8; SALT_SIZE];
    for (i, b) in salt.iter().enumerate() {
        mac_salt[i] = b ^ 0x3a;
    }
    let mac = sha512::pbkdf2_sha512_32(&cipher, &mac_salt, 2);
    Keys { cipher, mac }
}

fn le32(n: usize) -> [u8; 4] {
    [
        (n & 0xff) as u8,
        ((n >> 8) & 0xff) as u8,
        ((n >> 16) & 0xff) as u8,
        ((n >> 24) & 0xff) as u8,
    ]
}

/// The byte offset a page's ciphertext begins at: page 1's first 16 bytes
/// are the salt.
fn offset_of(number: usize) -> usize {
    if number == 1 {
        SALT_SIZE
    } else {
        0
    }
}

/// One encrypted page decrypted to what SQLite wrote (page 1's salt becomes
/// the SQLite header again, and the reserve stays zeroed).
pub fn decrypt_page(page: &[u8; PAGE_SIZE], number: usize, keys: &Keys) -> Result<[u8; PAGE_SIZE]> {
    let offset = offset_of(number);
    let body = &page[offset..PAGE_SIZE - RESERVE];
    let iv: &[u8; IV_SIZE] = page[PAGE_SIZE - RESERVE..PAGE_SIZE - HMAC_SIZE]
        .try_into()
        .unwrap();
    let mac = &page[PAGE_SIZE - HMAC_SIZE..PAGE_SIZE];

    let mut mac_input = Vec::with_capacity(PAGE_SIZE - HMAC_SIZE - offset + 4);
    mac_input.extend_from_slice(&page[offset..PAGE_SIZE - HMAC_SIZE]);
    mac_input.extend_from_slice(&le32(number));
    let want = sha512::hmac_sha512(&keys.mac, &[&mac_input]);
    if mac != want {
        if page.iter().all(|&b| b == 0) {
            return Ok([0u8; PAGE_SIZE]);
        }
        return Err(if number == 1 {
            Error::new("the key does not open this database (file is not a database)")
        } else {
            Error::new(format!(
                "page {number} fails its HMAC: the database is damaged"
            ))
        });
    }

    let mut out = [0u8; PAGE_SIZE];
    if number == 1 {
        out[..SALT_SIZE].copy_from_slice(&HEADER);
    }
    let plain = aes::cbc_decrypt(body, &keys.cipher, iv);
    out[offset..PAGE_SIZE - RESERVE].copy_from_slice(&plain);
    Ok(out)
}

/// A database's salt, or an error when the file is not encrypted.
pub fn salt_of(db: &[u8]) -> Result<[u8; SALT_SIZE]> {
    if db.len() < PAGE_SIZE {
        return Err(Error::new("the database is cut short"));
    }
    let salt: [u8; SALT_SIZE] = db[..SALT_SIZE].try_into().unwrap();
    if salt == HEADER {
        return Err(Error::new("the database is not encrypted"));
    }
    Ok(salt)
}

/// `db` (a whole number of pages) decrypted to plain SQLite bytes.
pub fn decrypt(db: &[u8], passphrase: &str) -> Result<Vec<u8>> {
    let salt = salt_of(db)?;
    if !db.len().is_multiple_of(PAGE_SIZE) {
        return Err(Error::new("the database is cut short"));
    }
    let keys = keys(passphrase, &salt);
    let mut out = vec![0u8; db.len()];
    for (n, plain) in out.as_chunks_mut::<PAGE_SIZE>().0.iter_mut().enumerate() {
        let page: &[u8; PAGE_SIZE] = db[n * PAGE_SIZE..n * PAGE_SIZE + PAGE_SIZE]
            .try_into()
            .unwrap();
        let decrypted = decrypt_page(page, n + 1, &keys)?;
        plain.copy_from_slice(&decrypted);
    }
    // A plain copy is not in WAL mode: bytes 18 and 19 say legacy
    // (rollback) so it opens without a -wal of its own.
    if out.len() >= 20 {
        out[18] = 1;
        out[19] = 1;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_derive_with_the_kdf() {
        let salt = [0u8; SALT_SIZE];
        let keys = keys("password", &salt);
        // The mac key is the cipher key re-run over the XORed salt.
        let mut mac_salt = [0u8; SALT_SIZE];
        for (i, b) in salt.iter().enumerate() {
            mac_salt[i] = b ^ 0x3a;
        }
        assert_eq!(
            keys.mac,
            sha512::pbkdf2_sha512_32(&keys.cipher, &mac_salt, 2)
        );
        assert_ne!(keys.cipher, keys.mac);
    }

    #[test]
    fn a_plain_file_is_not_encrypted() {
        let mut plain = vec![0u8; PAGE_SIZE];
        plain[..SALT_SIZE].copy_from_slice(&HEADER);
        assert!(salt_of(&plain)
            .unwrap_err()
            .message
            .contains("not encrypted"));
    }
}
