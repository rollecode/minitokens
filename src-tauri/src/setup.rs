//! Holds the window on a setup card until the server takes the read token, instead of loading a page that cannot read.

use std::thread::sleep;
use std::time::Duration;

use tauri::{Url, WebviewWindow};

use crate::config;
use crate::server::{self, Token};

const RECHECK: Duration = Duration::from_secs(3);

/// Waits for the server and a working token, then returns the page to load, or None when the card already loaded it.
pub fn ready(window: &WebviewWindow, first: Url) -> Option<Url> {
    server::wait(&first);
    let mut page = first;
    let mut shown = false;
    loop {
        if !matches!(server::token_check(&page, &token_of(&page)), Token::Refused) {
            if !shown {
                return Some(page);
            }
            // The webview ignores navigate() once the card was written into its blank page.
            let _ = window.eval(format!(
                "location.replace({})",
                serde_json::to_string(page.as_str()).unwrap_or_default()
            ));
            return None;
        }
        if !shown {
            let _ = window.eval(card());
            shown = true;
        }
        sleep(RECHECK);
        // The config may have been fixed since.
        if let Ok(next) = config::load().and_then(|cfg| crate::page_url(&cfg)) {
            page = next;
        }
    }
}

fn token_of(page: &Url) -> String {
    page.query_pairs()
        .find(|(k, _)| k == "token")
        .map(|(_, v)| v.into_owned())
        .unwrap_or_default()
}

fn card() -> String {
    let path = config::path().display().to_string();
    let text = format!(
        "<div style=\"font:13px -apple-system,system-ui,sans-serif;color:#eee;background:#000;border:1px solid #333;\
border-radius:14px;padding:14px 16px;margin:0;height:100vh;box-sizing:border-box\">\
<b style=\"font-size:14px\">The server refused the read token</b>\
<p style=\"color:#aaa;margin:8px 0\">Put the server's read_token as <code>token</code> in</p>\
<code style=\"color:#e0794f;word-break:break-all\">{path}</code>\
<p style=\"color:#777;margin:8px 0 0\">minitokens checks again every few seconds.</p></div>"
    );
    format!(
        "document.documentElement.style.background='transparent';document.body.style.margin='0';document.body.innerHTML={};",
        serde_json::to_string(&text).unwrap_or_default()
    )
}
