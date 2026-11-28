//! PIN hashing for the app lock.
use sha2::{Digest, Sha256};

const ROUNDS: u32 = 60_000;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

fn derive(pin: &str, salt: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(salt);
    h.update(pin.as_bytes());
    let mut d: [u8; 32] = h.finalize().into();
    for _ in 1..ROUNDS {
        let mut h = Sha256::new();
        h.update(d);
        h.update(salt);
        h.update(pin.as_bytes());
        d = h.finalize().into();
    }
    d
}

/// Returns (hash_hex, salt_hex).
pub fn make(pin: &str) -> (String, String) {
    let mut salt = [0u8; 16];
    if getrandom::fill(&mut salt).is_err() {
        // Fallback: time-based salt (should never happen on Windows).
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        salt.copy_from_slice(&t.to_le_bytes());
    }
    (hex(&derive(pin, &salt)), hex(&salt))
}

pub fn verify(pin: &str, hash_hex: &str, salt_hex: &str) -> bool {
    let (Some(salt), Some(want)) = (unhex(salt_hex), unhex(hash_hex)) else {
        return false;
    };
    let got = derive(pin, &salt);
    if want.len() != got.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in got.iter().zip(want.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// 4..=8 ASCII digits.
pub fn valid(pin: &str) -> bool {
    (4..=8).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let (h, s) = make("1234");
        assert!(verify("1234", &h, &s));
        assert!(!verify("1235", &h, &s));
        assert!(!verify("1234", "zz", &s));
        let (h2, _) = make("1234");
        assert_ne!(h, h2);
    }
    #[test]
    fn validity() {
        assert!(valid("1234") && valid("12345678"));
        assert!(!valid("123") && !valid("123456789") && !valid("12a4") && !valid("١٢٣٤"));
    }
}
