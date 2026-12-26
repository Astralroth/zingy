//! Zingy: server-rendered web components with Axum, Maud and htmx.
//!
//! - [`components`]: interface pieces; insert any of them in `html!` with `(…)`.
//! - [`Fields`]: forms, with what is sent and its errors.
//! - [`Hx`]: typed htmx attributes.
//! - [`Actions`]: toasts and events the server sends to the browser.
//! - [`Live`]: what someone changes, also in the pages that other people have open.
//! - [`Metrics`]: how many requests there are, how long they take and how many fail.
//! - [`Antivirus`]: looks for viruses in the files that people send, with ClamAV.
//! - [`Site`]: the layout shared by every page.
//! - `Migrations`: the tables of your application, with the feature of its database.
//! - `Jobs`: work done in the background that survives a restart, with the feature `jobs`.
//! - `Accounts`: who can sign in, their sessions and their pages, with the feature `accounts`.
//! - `Mailer`: emails through your mail server, with the feature `mail`.
//! - `Excel`: Excel files for people to download, with the feature `excel`.
//! - `testing`: tests of your application in a few lines, with the feature `testing`.
//! - [`auth`]: passwords, session cookies and a limit on attempts.
//! - [`set_language`]: everything that Zingy says, in Spanish.
//! - [`mount`]: adds the static assets, basic security and request logs to your routes.

/// Builds the examples of the guide.
#[cfg(doctest)]
#[doc = include_str!("../../docs/components.md")]
struct Guide;

/// Builds the example of the first page of the package.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;

#[cfg(all(
    feature = "jobs",
    not(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))
))]
compile_error!("the feature `jobs` of zingy also needs `postgres`, `mysql` or `sqlserver`");

#[cfg(all(
    feature = "accounts",
    not(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))
))]
compile_error!("the feature `accounts` of zingy also needs `postgres`, `mysql` or `sqlserver`");

#[cfg(all(
    feature = "accounts",
    any(feature = "postgres", feature = "mysql", feature = "sqlserver")
))]
pub mod accounts;
mod antivirus;
mod assets;
pub mod auth;
mod client;
pub mod components;
#[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
mod database;
mod error;
#[cfg(feature = "excel")]
mod excel;
mod fields;
mod hx;
#[cfg(all(
    feature = "jobs",
    any(feature = "postgres", feature = "mysql", feature = "sqlserver")
))]
pub mod jobs;
mod language;
mod live;
mod log;
#[cfg(feature = "mail")]
pub mod mail;
mod metrics;
#[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
mod migrations;
mod security;
mod serve;
mod site;
#[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
mod statements;
#[cfg(all(
    test,
    any(feature = "postgres", feature = "mysql", feature = "sqlserver")
))]
mod test_database;
#[cfg(feature = "testing")]
pub mod testing;

#[cfg(all(
    feature = "accounts",
    any(feature = "postgres", feature = "mysql", feature = "sqlserver")
))]
pub use accounts::{Account, Accounts};
pub use antivirus::{Antivirus, Scan};
pub use client::ClientIp;
#[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
pub use database::Database;
pub use error::WebError;
#[cfg(feature = "excel")]
pub use excel::{Cell, Excel};
pub use fields::{Choice, Fields, FormTexts, Input, valid_email};
pub use hx::{Actions, HtmxRequest, Hx};
#[cfg(all(
    feature = "jobs",
    any(feature = "postgres", feature = "mysql", feature = "sqlserver")
))]
pub use jobs::Jobs;
pub use language::{Language, set_language};
pub use live::Live;
pub use log::Actor;
#[cfg(feature = "mail")]
pub use mail::{Email, Mailer};
pub use metrics::Metrics;
#[cfg(any(feature = "postgres", feature = "mysql", feature = "sqlserver"))]
pub use migrations::Migrations;
pub use site::{ErrorTexts, Site};

use axum::{Router, middleware};

/// Everything you need to write a page.
pub mod prelude {
    pub use crate::components::*;
    pub use crate::{Actions, ErrorTexts, Fields, FormTexts, HtmxRequest, Hx, Site, WebError};
    pub use maud::{Html, ToHtml, html};
}

/// Adds the static assets, the cross-site request check, the security headers
/// and a log of each request, through `tracing`. Call it last, once every route is in place.
pub fn mount(routes: Router) -> Router {
    routes
        .merge(assets::routes())
        .layer(middleware::from_fn(security::protect))
        .layer(middleware::from_fn(log::requests))
}

/// Serves requests until Ctrl+C is pressed or, on Linux, until the system asks it to close, as
/// systemd and Docker do. The requests being answered finish first.
///
/// It closes the connections that say nothing: the ones that don't send a whole request, without
/// counting its content, in 30 seconds, or another one in 3 minutes, and the ones that stop for a
/// minute in the middle of a file. On the internet, still put a proxy in front, for HTTPS and for
/// whoever opens thousands of them. It speaks HTTP/1.1, as the proxies do with what is behind.
pub async fn serve(routes: Router, address: &str) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(address).await?;
    tracing::info!("Listening on http://{}", listener.local_addr()?);
    let closing = async {
        asked_to_close().await;
        live::close();
    };
    serve::run(listener, mount(routes), serve::Waits::default(), closing).await;
    Ok(())
}

/// Waits for Ctrl+C, or for the signal that systemd and Docker send.
pub(crate) async fn asked_to_close() {
    let ctrl_c = async {
        if tokio::signal::ctrl_c().await.is_err() {
            // It can't be known: only the other one is left.
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminate) = signal(SignalKind::terminate()) {
            tokio::select! {
                () = ctrl_c => {}
                _ = terminate.recv() => {}
            }
            return;
        }
    }
    ctrl_c.await;
}

#[cfg(all(test, unix))]
mod tests {
    use std::{process::Command, time::Duration};

    #[tokio::test]
    async fn closes_when_the_system_asks() {
        let closing = tokio::spawn(super::asked_to_close());
        // Until it listens, the signal would end the tests.
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(!closing.is_finished());
        let id = std::process::id().to_string();
        assert!(
            Command::new("kill")
                .args(["-TERM", &id])
                .status()
                .unwrap()
                .success()
        );
        let closed = tokio::time::timeout(Duration::from_secs(10), closing).await;
        closed.expect("it doesn't close").unwrap();
    }
}
