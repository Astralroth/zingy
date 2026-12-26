//! Building blocks for signing in: passwords, session cookies and a limit on
//! attempts. Where users and sessions are stored is up to the application.

#[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
mod shared;

#[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
pub use shared::SharedAttempts;

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::{
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

use crate::WebError;

/// Each hash takes about 19 MiB: this keeps a burst of sign-ins from using up
/// the memory.
static HASHING: Semaphore = Semaphore::const_new(4);

/// Runs slow password work without holding up other requests.
async fn hashing<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, WebError> {
    let internal = |e: &dyn std::fmt::Display| WebError::Internal(e.to_string());
    let permit = HASHING.acquire().await.map_err(|e| internal(&e))?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        work()
    })
    .await
    .map_err(|e| internal(&e))
}

/// Turns a password into the text to store, using Argon2id.
pub async fn hash_password(password: String) -> Result<String, WebError> {
    hashing(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|h| h.to_string())
    })
    .await?
    .map_err(|e| WebError::Internal(e.to_string()))
}

/// Checks a password against its stored hash.
///
/// Pass `None` when the user doesn't exist: it takes the same time, so the
/// response doesn't reveal which accounts exist.
pub async fn verify_password(password: String, hash: Option<String>) -> Result<bool, WebError> {
    hashing(move || {
        let argon2 = Argon2::default();
        let Some(hash) = hash else {
            let _ = argon2.hash_password(password.as_bytes());
            return false;
        };
        PasswordHash::new(&hash)
            .is_ok_and(|hash| argon2.verify_password(password.as_bytes(), &hash).is_ok())
    })
    .await
}

/// 256 random bits, as text.
pub fn random_token() -> Result<String, WebError> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|e| WebError::Internal(e.to_string()))?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// What to store of a random token, so that a leaked database can't be used to
/// recover it. Passwords need [`hash_password`] instead.
pub fn digest(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

// With `__Host-`, the browser only accepts it over HTTPS (or on localhost) and
// never from another subdomain.
const COOKIE: &str = "__Host-session";

/// Secret that identifies a session. Only the browser keeps it: store its
/// [`digest`](Self::digest), so a leaked database doesn't give access.
pub struct SessionToken(String);

impl SessionToken {
    pub fn new() -> Result<Self, WebError> {
        random_token().map(Self)
    }

    /// Reads the session cookie of a request.
    pub fn from_headers(headers: &HeaderMap) -> Option<Self> {
        cookie(headers, COOKIE).map(|token| Self(token.to_owned()))
    }

    pub fn digest(&self) -> Vec<u8> {
        digest(&self.0)
    }

    /// `Set-Cookie` header that starts the session.
    pub fn cookie(&self, duration: Duration) -> HeaderValue {
        set_cookie(COOKIE, &self.0, duration.as_secs())
    }

    /// `Set-Cookie` header that removes the session from the browser.
    pub fn clear_cookie() -> HeaderValue {
        set_cookie(COOKIE, "", 0)
    }
}

pub(crate) fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let cookies = headers.get_all(header::COOKIE).iter();
    // Others can have any text, and all of them share the header.
    let mut pairs = cookies.flat_map(|v| v.as_bytes().split(|b| *b == b';'));
    pairs.find_map(|pair| {
        let (own, value) = std::str::from_utf8(pair).ok()?.trim().split_once('=')?;
        (own == name).then_some(value)
    })
}

pub(crate) fn set_cookie(name: &str, value: &str, max_age: u64) -> HeaderValue {
    let cookie =
        format!("{name}={value}; Path=/; Max-Age={max_age}; Secure; HttpOnly; SameSite=Lax");
    HeaderValue::from_str(&cookie).expect("the token is hexadecimal")
}

/// Sends the browser to another page, whether htmx made the request or not.
pub fn redirect(request: &HeaderMap, url: &str) -> Response {
    if request.get("hx-request").is_some_and(|v| v == "true") {
        ([("hx-redirect", url)], ()).into_response()
    } else {
        (StatusCode::SEE_OTHER, [(header::LOCATION, url)]).into_response()
    }
}

/// Limits how many times something can be tried, such as signing in to an
/// account. It is kept in memory: each copy of the application has its own. With the feature of
/// your database, `SharedAttempts` counts the ones of all the copies together.
#[derive(Clone)]
pub struct Attempts {
    max: u32,
    window: Duration,
    tried: Arc<Mutex<HashMap<String, (u32, Instant)>>>,
}

impl Attempts {
    const MAX_KEYS: usize = 10_000;

    /// Allows `max` attempts per key in each `window`.
    pub fn new(max: u32, window: Duration) -> Self {
        Self {
            max,
            window,
            tried: Arc::default(),
        }
    }

    /// Counts an attempt and says whether it can go ahead.
    pub fn allow(&self, key: &str) -> bool {
        let mut tried = self.tried.lock().unwrap_or_else(PoisonError::into_inner);
        if tried.len() >= Self::MAX_KEYS && !tried.contains_key(key) {
            tried.retain(|_, (_, start)| start.elapsed() < self.window);
            if tried.len() >= Self::MAX_KEYS {
                let oldest = tried.iter().min_by_key(|(_, (_, start))| *start);
                if let Some(oldest) = oldest.map(|(key, _)| key.clone()) {
                    tried.remove(&oldest);
                }
            }
        }
        let (count, start) = tried.entry(key.to_owned()).or_insert((0, Instant::now()));
        if start.elapsed() >= self.window {
            (*count, *start) = (0, Instant::now());
        }
        *count = count.saturating_add(1);
        *count <= self.max
    }

    /// Forgets the attempts, after a successful one.
    pub fn clear(&self, key: &str) {
        self.tried
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn verifies_passwords() {
        let hash = hash_password("correct horse".into()).await.unwrap();
        assert!(hash.starts_with("$argon2id$") && !hash.contains("horse"));
        let verify = |password: &str, hash| verify_password(password.into(), hash);
        assert!(verify("correct horse", Some(hash.clone())).await.unwrap());
        assert!(!verify("wrong", Some(hash)).await.unwrap());
        assert!(!verify("anything", None).await.unwrap());
        assert!(!verify("anything", Some("not a hash".into())).await.unwrap());
    }

    #[test]
    fn reads_its_own_cookie() {
        let token = SessionToken::new().unwrap();
        let mut headers = HeaderMap::new();
        assert!(SessionToken::from_headers(&headers).is_none());
        let cookie = format!("theme=dark; {COOKIE}={}; other=1", token.0);
        headers.insert(header::COOKIE, cookie.parse().unwrap());
        assert_eq!(
            SessionToken::from_headers(&headers).unwrap().digest(),
            token.digest()
        );
        // The cookies of others can have any text.
        let cookie = format!("name=José; {COOKIE}={}", token.0);
        let cookie = HeaderValue::from_bytes(cookie.as_bytes()).unwrap();
        headers.insert(header::COOKIE, cookie);
        assert!(SessionToken::from_headers(&headers).is_some());
        assert_ne!(SessionToken::new().unwrap().digest(), token.digest());
    }

    #[test]
    fn limits_attempts() {
        let attempts = Attempts::new(2, Duration::from_secs(60));
        assert!(attempts.allow("a") && attempts.allow("a") && !attempts.allow("a"));
        assert!(attempts.allow("b"));
        attempts.clear("a");
        assert!(attempts.allow("a"));
        let expired = Attempts::new(1, Duration::ZERO);
        assert!(expired.allow("a") && expired.allow("a"));
    }
}
