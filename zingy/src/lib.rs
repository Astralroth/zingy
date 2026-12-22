//! Zingy: server-rendered web components with Axum, Maud and htmx.
//!
//! - [`components`]: interface pieces; insert any of them in `html!` with `(…)`.
//! - [`Hx`]: typed htmx attributes.
//! - [`Actions`]: toasts and events the server sends to the browser.
//! - [`Site`]: the layout shared by every page.
//! - [`auth`]: passwords, session cookies and a limit on attempts.
//! - [`mount`]: adds the static assets and basic security to your routes.

mod assets;
pub mod auth;
pub mod components;
mod error;
mod hx;
mod security;
mod site;

pub use error::WebError;
pub use hx::{Actions, HtmxRequest, Hx};
pub use site::Site;

use axum::{Router, middleware};

/// Everything you need to write a page.
pub mod prelude {
    pub use crate::components::*;
    pub use crate::{Actions, HtmxRequest, Hx, Site, WebError};
    pub use maud::{Html, ToHtml, html};
}

/// Adds the static assets, the cross-site request check and the security
/// headers. Call it last, once every route is in place.
pub fn mount(routes: Router) -> Router {
    routes
        .merge(assets::routes())
        .layer(middleware::from_fn(security::protect))
}

/// Serves requests until Ctrl+C is pressed.
pub async fn serve(routes: Router, address: &str) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(address).await?;
    println!("Listening on http://{}", listener.local_addr()?);
    axum::serve(listener, mount(routes))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
}
