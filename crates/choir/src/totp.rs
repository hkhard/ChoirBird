//! COND-05: the rehearsal code. A TOTP (RFC 6238: HMAC-SHA-1, 30 s steps)
//! over the choir's secret, shown on the conductor's screen; a member types
//! it to prove they are at the rehearsal. The clearinghouse checks it with
//! one step of drift either way.

use hmac::{Hmac, Mac};
use sha1::Sha1;

/// Seconds per code.
pub const STEP: u64 = 30;
/// Digits in a rehearsal code.
pub const DIGITS: u32 = 6;

/// HOTP (RFC 4226) value of `counter`, `digits` long with leading zeros.
pub fn hotp(secret: &[u8], counter: u64, digits: u32) -> String {
    let mut mac = Hmac::<Sha1>::new_from_slice(secret).expect("any key length");
    mac.update(&counter.to_be_bytes());
    let h = mac.finalize().into_bytes();
    let off = (h[19] & 0x0f) as usize;
    let bin = (u32::from(h[off]) & 0x7f) << 24
        | u32::from(h[off + 1]) << 16
        | u32::from(h[off + 2]) << 8
        | u32::from(h[off + 3]);
    let m = 10u64.pow(digits);
    format!("{:0width$}", u64::from(bin) % m, width = digits as usize)
}

/// TOTP at Unix time `unix` (seconds).
pub fn totp(secret: &[u8], unix: u64, digits: u32) -> String {
    hotp(secret, unix / STEP, digits)
}

/// The 6-digit rehearsal code for a base32 secret at `unix`, or `None` if
/// the secret is not valid base32.
pub fn rehearsal_code(secret_b32: &str, unix: u64) -> Option<String> {
    base32_decode(secret_b32).map(|s| totp(&s, unix, DIGITS))
}

/// Seconds until the code shown at `unix` changes (1..=30).
pub fn seconds_left(unix: u64) -> u64 {
    STEP - unix % STEP
}

/// COND-10: the seconds per code a conductor may choose.
pub const STEPS: [u64; 3] = [30, 60, 180];

/// COND-10: the rehearsal code with `step` seconds per code.
pub fn rehearsal_code_step(secret_b32: &str, unix: u64, step: u64) -> Option<String> {
    let step = step.max(1);
    base32_decode(secret_b32).map(|s| hotp(&s, unix / step, DIGITS))
}

/// COND-10: seconds until the code with `step` seconds per code changes.
pub fn seconds_left_step(unix: u64, step: u64) -> u64 {
    let step = step.max(1);
    step - unix % step
}

/// Does `code` match at `unix`, allowing one step of drift either way?
pub fn check(secret: &[u8], code: &str, unix: u64) -> bool {
    let code = code.trim();
    let counter = unix / STEP;
    [counter.saturating_sub(1), counter, counter + 1]
        .iter()
        .any(|&c| hotp(secret, c, DIGITS) == code)
}

const B32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// RFC 4648 base32 without padding.
pub fn base32_encode(b: &[u8]) -> String {
    let mut out = String::new();
    let (mut buf, mut bits) = (0u32, 0);
    for &x in b {
        buf = (buf << 8) | u32::from(x);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(B32[((buf >> bits) & 31) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(B32[((buf << (5 - bits)) & 31) as usize] as char);
    }
    out
}

/// RFC 4648 base32, case-insensitive; spaces, dashes and `=` are ignored.
pub fn base32_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u32, 0);
    for c in s.chars().filter(|c| !matches!(c, ' ' | '-' | '=')) {
        let v = B32
            .iter()
            .position(|&x| x as char == c.to_ascii_uppercase())? as u32;
        buf = (buf << 5) | v;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cond_05_totp_matches_rfc_6238_sha1_vectors() {
        let k = b"12345678901234567890";
        for (t, want) in [
            (59, "94287082"),
            (1111111109, "07081804"),
            (1111111111, "14050471"),
            (1234567890, "89005924"),
            (2000000000, "69279037"),
            (20000000000, "65353130"),
        ] {
            assert_eq!(totp(k, t, 8), want, "t = {t}");
            assert_eq!(totp(k, t, 6), want[2..], "6 digits at t = {t}");
        }
    }

    #[test]
    fn cond_10_codes_follow_the_chosen_step() {
        let b32 = base32_encode(b"choir secret bytes!!");
        // 30 s is the old code exactly.
        assert_eq!(
            rehearsal_code_step(&b32, 1_000_000, 30),
            rehearsal_code(&b32, 1_000_000)
        );
        // A 3-minute code stays the same for the whole 3 minutes.
        let start = 1_000_000 - 1_000_000 % 180;
        let first = rehearsal_code_step(&b32, start, 180).unwrap();
        assert_eq!(rehearsal_code_step(&b32, start + 179, 180).unwrap(), first);
        assert_eq!(seconds_left_step(start, 180), 180);
        assert_eq!(seconds_left_step(start + 179, 180), 1);
        assert_eq!(seconds_left_step(start + 30, 60), 60 - (start + 30) % 60);
        assert_eq!(STEPS, [30, 60, 180]);
    }

    #[test]
    fn cond_05_rehearsal_code_allows_one_step_of_drift() {
        let secret = b"choir secret bytes!!";
        let b32 = base32_encode(secret);
        let code = rehearsal_code(&b32, 1_000_000).unwrap();
        assert_eq!(code.len(), 6);
        assert!(check(secret, &code, 1_000_000));
        assert!(check(secret, &code, 1_000_000 + 30));
        assert!(check(secret, &code, 1_000_000 - 30));
        assert!(!check(secret, &code, 1_000_000 + 90));
        assert!(!check(secret, "000000x", 1_000_000));
        assert_eq!(seconds_left(1_000_000), 30 - 1_000_000 % 30);
    }

    #[test]
    fn cond_05_base32_round_trip_and_rfc_vectors() {
        assert_eq!(base32_encode(b"foobar"), "MZXW6YTBOI");
        assert_eq!(base32_decode("mzxw6ytboi======").unwrap(), b"foobar");
        for n in 0..40 {
            let v: Vec<u8> = (0..n).map(|i| (i * 37 + 11) as u8).collect();
            assert_eq!(base32_decode(&base32_encode(&v)).unwrap(), v);
        }
        assert!(base32_decode("not base32!").is_none());
        assert!(rehearsal_code("1!", 0).is_none());
    }
}
