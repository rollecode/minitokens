//! Decides which addresses load in the window and which go to the default browser.

use tauri::Url;

/// Only the mini page itself stays in the window.
pub fn stays_in_window(next: &Url, page: &Url) -> bool {
    if next.scheme() == "about" {
        return true;
    }
    next.origin() == page.origin() && next.path() == page.path()
}

#[cfg(test)]
mod tests {
    use super::stays_in_window;
    use tauri::Url;

    fn url(s: &str) -> Url {
        Url::parse(s).unwrap()
    }

    #[test]
    fn mini_page_stays() {
        let page = url("http://127.0.0.1:8790/mini.html?token=a");
        assert!(stays_in_window(
            &url("http://127.0.0.1:8790/mini.html?token=b"),
            &page
        ));
        assert!(stays_in_window(&url("about:blank"), &page));
    }

    #[test]
    fn dashboard_on_same_server_leaves() {
        let page = url("http://127.0.0.1:8790/mini.html?token=a");
        assert!(!stays_in_window(&url("http://127.0.0.1:8790/"), &page));
        assert!(!stays_in_window(&url("https://example.com/"), &page));
    }
}
