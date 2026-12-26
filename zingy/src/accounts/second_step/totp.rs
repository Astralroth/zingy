//! The codes of the authenticator apps (RFC 6238), and how what they need is written, drawn and
//! kept.

use crate::{
    WebError,
    accounts::{as_text, encode},
};
use chacha20poly1305::{
    XChaCha20Poly1305, XNonce,
    aead::{Aead, KeyInit, Payload},
};
use hmac::{Hmac, Mac};
use maud::{Html, html};
use qrcodegen::{QrCode, QrCodeEcc};
use sha1::Sha1;
use sha2::{Digest, Sha256};

/// How long each code lasts, in milliseconds. Many apps only know this one, SHA-1 and 6 digits.
const PERIOD: i64 = 30_000;

/// The ones of base 32.
const LETTERS: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// The number that the digits come from (RFC 4226).
fn hotp(secret: &[u8], step: u64) -> u32 {
    let mut mac = <Hmac<Sha1> as KeyInit>::new_from_slice(secret).expect("any length is right");
    mac.update(&step.to_be_bytes());
    let hash = mac.finalize().into_bytes();
    let start = usize::from(hash[19] & 15);
    let number = hash[start..start + 4].iter();
    number.fold(0, |all, byte| (all << 8) | u32::from(*byte)) & 0x7fff_ffff
}

/// What the app and the server know. The size is the one that the RFC recommends.
#[derive(Clone, PartialEq)]
pub(super) struct Secret([u8; 20]);

impl Secret {
    pub fn new() -> Result<Self, WebError> {
        random().map(Self)
    }

    /// As [`Self::text`] writes it.
    pub fn read(text: &str) -> Option<Self> {
        from_base32(text)?.try_into().ok().map(Self)
    }

    /// The key that people type in the app.
    pub fn text(&self) -> String {
        base32(&self.0)
    }

    pub fn code(&self, step: i64) -> String {
        let step = step.try_into().unwrap_or(0);
        format!("{:06}", hotp(&self.0, step) % 1_000_000)
    }

    /// The step of a code, if it is the current one, the one before or the one after: the clocks
    /// aren't exact. Only the ones after `last` are valid.
    pub fn step_of(&self, code: &str, now: i64, last: i64) -> Option<i64> {
        let current = now / PERIOD;
        (current - 1..=current + 1).find(|step| *step > last && self.code(*step) == code)
    }

    /// The address that the apps read.
    pub fn url(&self, site: &str, email: &str) -> String {
        // The one that separates both can't be in them, not even encoded.
        let part = |text: &str| encode(&text.replace(':', " ")).replace('/', "%2F");
        let (site, email, secret) = (part(site), part(email), self.text());
        format!(
            "otpauth://totp/{site}:{email}?secret={secret}&issuer={site}\
             &algorithm=SHA1&digits=6&period=30"
        )
    }
}

pub(super) fn random<const N: usize>() -> Result<[u8; N], WebError> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|e| WebError::Internal(e.to_string()))?;
    Ok(bytes)
}

/// Only for groups of 5 bytes, which fill their 8 letters.
pub(super) fn base32(bytes: &[u8]) -> String {
    debug_assert!(bytes.len().is_multiple_of(5));
    let letters = |group: &[u8]| {
        let all = group
            .iter()
            .fold(0_usize, |all, byte| (all << 8) | usize::from(*byte));
        (0..8).rev().map(move |i| LETTERS[(all >> (5 * i)) & 31])
    };
    bytes.chunks(5).flat_map(letters).map(char::from).collect()
}

fn from_base32(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(8) {
        return None;
    }
    let mut bytes = Vec::new();
    for group in text.as_bytes().chunks(8) {
        let mut all = 0_u64;
        for letter in group {
            let value = (0_u64..).zip(LETTERS).find(|(_, own)| *own == letter)?.0;
            all = (all << 5) | value;
        }
        bytes.extend(&all.to_be_bytes()[3..]);
    }
    Some(bytes)
}

/// Draws a text for the camera of a phone. `None` if it doesn't fit.
pub(super) fn qr(text: &str, label: &str) -> Option<Html> {
    let code = QrCode::encode_text(text, QrCodeEcc::Medium).ok()?;
    let mut path = String::new();
    for y in 0..code.size() {
        for x in (0..code.size()).filter(|x| code.get_module(*x, y)) {
            path.push_str(&format!("M{x} {y}h1v1h-1z"));
        }
    }
    // Cameras need the empty space around it, and black over white also with the dark theme.
    let size = code.size() + 8;
    Some(html! {
        svg width="220" height="220" viewBox={ "-4 -4 " (size) " " (size) } role="img"
            aria-label=(label) shape-rendering="crispEdges" {
            rect x="-4" y="-4" width=(size) height=(size) fill="#fff" {}
            path d=(path) fill="#000" {}
        }
    })
}

/// How the secrets are kept: encrypted if the application gives a key.
pub(super) struct Key(Option<XChaCha20Poly1305>);

impl Key {
    pub fn new(key: Option<&str>) -> Self {
        Self(key.map(|key| {
            let digest = Sha256::digest(format!("zingy second step\n{key}"));
            XChaCha20Poly1305::new(&digest)
        }))
    }

    /// The text for the table. It only works for this account.
    pub fn close(&self, account: i64, secret: &Secret) -> Result<String, WebError> {
        let Some(cipher) = &self.0 else {
            return Ok(format!("plain:{}", secret.text()));
        };
        let nonce: [u8; 24] = random()?;
        let payload = Payload {
            msg: &secret.0,
            aad: &account.to_be_bytes(),
        };
        let closed = cipher.encrypt(&XNonce::from(nonce), payload);
        let closed = closed.map_err(|e| WebError::Internal(e.to_string()))?;
        Ok(format!("sealed:{}{}", as_text(&nonce), as_text(&closed)))
    }

    /// One without encryption is read even with a key: it was kept before having it.
    pub fn open(&self, account: i64, kept: &str) -> Result<Secret, WebError> {
        let secret = match kept.split_once(':') {
            Some(("plain", text)) => Secret::read(text),
            Some(("sealed", text)) => self.unseal(account, text),
            _ => None,
        };
        secret.ok_or_else(|| {
            WebError::Internal(format!(
                "the second step of account:{account} can't be read: `SecondStep::key` is \
                 missing, or isn't the one it was kept with"
            ))
        })
    }

    fn unseal(&self, account: i64, text: &str) -> Option<Secret> {
        let byte = |pair: &[u8]| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok();
        let bytes: Vec<u8> = text.as_bytes().chunks(2).map(byte).collect::<Option<_>>()?;
        let (nonce, closed) = bytes.split_first_chunk::<24>()?;
        let payload = Payload {
            msg: closed,
            aad: &account.to_be_bytes(),
        };
        let open = self.0.as_ref()?.decrypt(&XNonce::from(*nonce), payload);
        open.ok()?.try_into().ok().map(Secret)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RFC: &[u8; 20] = b"12345678901234567890";

    /// Appendix D of RFC 4226, and the ones with SHA-1 of appendix B of RFC 6238.
    #[test]
    fn follows_the_standard() {
        let secret = Secret(*RFC);
        let codes = [
            "755224", "287082", "359152", "969429", "338314", "254676", "287922", "162583",
            "399871", "520489",
        ];
        for (step, code) in (0..).zip(codes) {
            assert_eq!(secret.code(step), code);
        }
        for (seconds, code) in [
            (59, 94_287_082),
            (1_111_111_109, 7_081_804),
            (1_111_111_111, 14_050_471),
            (1_234_567_890, 89_005_924),
            (2_000_000_000, 69_279_037),
            (20_000_000_000_u64, 65_353_130),
        ] {
            assert_eq!(hotp(RFC, seconds / 30) % 100_000_000, code);
        }
    }

    #[test]
    fn accepts_one_step_before_and_after() {
        let secret = Secret(*RFC);
        for now in [100 * PERIOD, 101 * PERIOD - 1] {
            for step in 97..=103 {
                let found = secret.step_of(&secret.code(step), now, 0);
                assert_eq!(found, (99..=101).contains(&step).then_some(step));
            }
            // Neither the last one nor the ones before it.
            assert_eq!(secret.step_of(&secret.code(100), now, 100), None);
            assert_eq!(secret.step_of(&secret.code(99), now, 100), None);
            assert_eq!(secret.step_of(&secret.code(101), now, 100), Some(101));
            assert_eq!(secret.step_of("", now, 0), None);
        }
    }

    #[test]
    fn writes_the_key_for_the_app() {
        let secret = Secret(*RFC);
        assert_eq!(secret.text(), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert!(Secret::read(&secret.text()) == Some(secret.clone()));
        for wrong in [
            "",
            "GEZDGNBV",
            "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJ1",
            "ñ234567",
        ] {
            assert!(Secret::read(wrong).is_none(), "{wrong}");
        }
        let url = secret.url("A & B: tasks/x", "ana+1@example.com");
        assert_eq!(
            url,
            "otpauth://totp/A%20%26%20B%20%20tasks%2Fx:ana%2B1%40example.com\
             ?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=A%20%26%20B%20%20tasks%2Fx\
             &algorithm=SHA1&digits=6&period=30"
        );
        let drawn = qr(&url, "The key").unwrap().into_string();
        // The policy of the pages forbids styles inside them.
        assert!(drawn.starts_with("<svg") && !drawn.contains("style"));
        assert!(qr(&"a".repeat(5000), "").is_none());
    }

    #[test]
    fn keeps_it_encrypted_with_a_key() {
        let secret = Secret(*RFC);
        let (none, own) = (Key::new(None), Key::new(Some("the key of the application")));
        let plain = none.close(7, &secret).unwrap();
        let sealed = own.close(7, &secret).unwrap();
        assert!(plain.contains(&secret.text()) && !sealed.contains(&secret.text()));
        assert!(sealed.len() <= 200 && sealed != own.close(7, &secret).unwrap());
        for (key, kept) in [(&none, &plain), (&own, &plain), (&own, &sealed)] {
            assert!(key.open(7, kept).unwrap() == secret);
        }
        let other = Key::new(Some("another key"));
        assert!(none.open(7, &sealed).is_err() && other.open(7, &sealed).is_err());
        // Copied to another account, or changed.
        assert!(own.open(8, &sealed).is_err());
        assert!(own.open(7, &sealed[..sealed.len() - 2]).is_err());
        assert!(own.open(7, "sealed:").is_err() && own.open(7, "").is_err());
    }
}
