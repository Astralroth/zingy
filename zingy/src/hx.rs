use crate::components::Tone;
use axum::{
    extract::FromRequestParts,
    http::{HeaderValue, request::Parts},
    response::{IntoResponseParts, ResponseParts},
};
use serde_json::{Map, Value, json};
use std::convert::Infallible;

/// htmx attributes for a component.
///
/// ```
/// use zingy::Hx;
/// let hx = Hx::get("/customers/new").target("#modal");
/// ```
#[derive(Clone, Debug, Default)]
pub struct Hx {
    pub(crate) get: Option<String>,
    pub(crate) post: Option<String>,
    pub(crate) put: Option<String>,
    pub(crate) delete: Option<String>,
    pub(crate) target: Option<String>,
    pub(crate) swap: Option<String>,
    pub(crate) include: Option<String>,
    pub(crate) confirm: Option<String>,
    pub(crate) push_url: Option<&'static str>,
}

impl Hx {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            get: Some(url.into()),
            ..Self::default()
        }
    }
    pub fn post(url: impl Into<String>) -> Self {
        Self {
            post: Some(url.into()),
            ..Self::default()
        }
    }
    pub fn put(url: impl Into<String>) -> Self {
        Self {
            put: Some(url.into()),
            ..Self::default()
        }
    }
    pub fn delete(url: impl Into<String>) -> Self {
        Self {
            delete: Some(url.into()),
            ..Self::default()
        }
    }
    /// CSS selector of the element that receives the response.
    pub fn target(mut self, selector: impl Into<String>) -> Self {
        self.target = Some(selector.into());
        self
    }
    /// How the response is inserted: `innerHTML`, `outerHTML`, `none`…
    pub fn swap(mut self, mode: impl Into<String>) -> Self {
        self.swap = Some(mode.into());
        self
    }
    /// CSS selector of fields outside the element to send too.
    pub fn include(mut self, selector: impl Into<String>) -> Self {
        self.include = Some(selector.into());
        self
    }
    /// Asks before sending the request. The button to accept has the same text as the
    /// one that was pressed.
    pub fn confirm(mut self, question: impl Into<String>) -> Self {
        self.confirm = Some(question.into());
        self
    }
    /// Shows the request's URL in the address bar.
    pub fn push_url(mut self) -> Self {
        self.push_url = Some("true");
        self
    }
}

/// Whether htmx expects a fragment (`true`) or the whole page must be sent.
#[derive(Clone, Copy, Debug)]
pub struct HtmxRequest(pub bool);

impl<S: Send + Sync> FromRequestParts<S> for HtmxRequest {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Infallible> {
        let is = |name| parts.headers.get(name).is_some_and(|v| v == "true");
        // When going back in history, htmx needs the whole page.
        Ok(Self(is("hx-request") && !is("hx-history-restore-request")))
    }
}

/// Toasts and events that travel with a response.
///
/// Return it next to the content: `(Actions::new().toast(…), html! {})`.
#[derive(Clone, Debug, Default)]
pub struct Actions {
    own: Map<String, Value>,
    announced: Vec<String>,
}

/// Events for the pages of other people. See [`Live`](crate::Live).
#[derive(Clone)]
pub(crate) struct Announced(pub Vec<String>);

impl Actions {
    pub fn new() -> Self {
        Self::default()
    }
    /// Shows a temporary message.
    pub fn toast(mut self, tone: Tone, text: impl Into<String>) -> Self {
        let toast = json!({ "tone": tone.class(), "text": text.into() });
        self.own.insert("zingy:toast".into(), toast);
        self
    }
    /// Fires an event other elements can listen to in order to refresh. With
    /// [`Live`](crate::Live), also in the pages that other people have open.
    pub fn event(mut self, name: impl Into<String>) -> Self {
        let name = name.into();
        self.own.insert(name.clone(), Value::Bool(true));
        self.announce(name)
    }
    /// Fires an event only in the pages that other people have open, for when this one is
    /// already up to date. It needs [`Live`](crate::Live).
    pub fn announce(mut self, name: impl Into<String>) -> Self {
        self.announced.push(name.into());
        self
    }
}

impl IntoResponseParts for Actions {
    type Error = Infallible;

    fn into_response_parts(self, mut parts: ResponseParts) -> Result<ResponseParts, Infallible> {
        if !self.own.is_empty() {
            let value = HeaderValue::from_str(&ascii_json(&Value::Object(self.own)))
                .expect("escaped JSON is printable ASCII");
            parts.headers_mut().insert("hx-trigger", value);
        }
        if !self.announced.is_empty() {
            parts.extensions_mut().insert(Announced(self.announced));
        }
        Ok(parts)
    }
}

/// HTTP headers don't carry accents reliably, so they are written as `\u00e1`.
fn ascii_json(value: &Value) -> String {
    let mut out = String::new();
    for c in value.to_string().chars() {
        if (' '..='~').contains(&c) {
            out.push(c);
        } else {
            for unit in c.encode_utf16(&mut [0; 2]) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_json_preserves_the_text() {
        let original = json!({ "text": "Ñandú \"ok\" 🎉\n\u{7f}" });
        let escaped = ascii_json(&original);
        assert!(HeaderValue::from_str(&escaped).is_ok() && escaped.is_ascii());
        assert_eq!(serde_json::from_str::<Value>(&escaped).unwrap(), original);
    }
}
