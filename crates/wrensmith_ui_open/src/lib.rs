// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Opens a web page or a folder outside of the app, in the browser and the file manager of the person.
//!
//! On Linux, GPUI starts the program of the desktop for that. It is the one start of a program that does not go
//! through `wrensmith_process`, for two reasons. What `wrensmith_process` starts ends with the app, and a browser
//! has to stay. And only GPUI can ask Wayland for the token that brings the browser to the front.
//!
//! A lint in `clippy.toml` refuses the functions of GPUI everywhere else, so nothing opens unchecked.
//!
//! - `address`: what a page or a mail address of somebody else may be

mod address;

use std::path::Path;

use gpui_kit::App;

pub use address::Address;

/// Opens a page of ours in the browser. Only the code of the app names it, and it begins with `https`.
///
/// Nothing opens for another address, and the log says so.
pub fn open_page(page: &'static str, cx: &App) {
    if is_page(page) {
        open(page, cx);
    } else {
        tracing::error!(page, "a page of ours does not begin with https");
    }
}

/// Opens a page of a site that only the code of the app names, such as the one about a type. The rest of the address comes
/// from the data of the app, and it cannot lead to another site.
pub fn open_page_of(site: &'static str, rest: &str, cx: &App) {
    let page = format!("{site}{rest}");
    let host = |text: &str| Address::new(text).map(|address| address.goes_to().to_owned());
    if is_page(&page) && site.ends_with('/') && host(&page) == host(site) {
        open(&page, cx);
    } else {
        tracing::error!(site, "a page is not one of its site");
    }
}

/// Opens an address that somebody else wrote.
///
/// Show the person the whole address first, and call this only when they agreed.
pub fn open_address(address: &Address, cx: &App) {
    open(address.as_str(), cx);
}

/// Shows a file or a folder in the file manager.
#[expect(
    clippy::disallowed_methods,
    reason = "this is the one place that opens something outside of the app"
)]
pub fn show_in_folder(path: &Path, cx: &App) {
    cx.reveal_path(path);
}

#[expect(
    clippy::disallowed_methods,
    reason = "this is the one place that opens something outside of the app"
)]
fn open(address: &str, cx: &App) {
    cx.open_url(address);
}

/// Says whether this can be a page of ours. A test of each part that has pages can ask it too.
#[must_use]
pub fn is_page(address: &str) -> bool {
    address.starts_with("https://") && Address::new(address).is_some()
}

#[cfg(test)]
mod tests {
    use gpui_kit::{TestAppContext, gpui};

    use super::*;

    #[gpui::test]
    fn only_a_page_with_https_opens_by_itself(cx: &mut TestAppContext) {
        for wrong in [
            "http://wrensmith.eu",
            "mailto:a@b.example",
            "file:///etc/passwd",
            "vscode://file/a",
            "https://",
            "",
        ] {
            cx.update(|cx| open_page(wrong, cx));
            assert_eq!(cx.opened_url(), None, "{wrong}");
        }
        cx.update(|cx| open_page("https://wrensmith.eu/docs/", cx));
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://wrensmith.eu/docs/")
        );
    }

    #[gpui::test]
    fn a_page_of_a_site_stays_on_it(cx: &mut TestAppContext) {
        for (site, rest) in [
            ("https://docs.rs", "@evil.example/"),
            ("http://docs.rs/", "bevy"),
            ("https://docs.rs/", "a\nb"),
        ] {
            cx.update(|cx| open_page_of(site, rest, cx));
            assert_eq!(cx.opened_url(), None, "{site}{rest}");
        }
        cx.update(|cx| open_page_of("https://docs.rs/", "bevy/?search=Name", cx));
        assert_eq!(
            cx.opened_url().as_deref(),
            Some("https://docs.rs/bevy/?search=Name")
        );
    }

    #[gpui::test]
    fn an_address_opens_as_the_person_saw_it(cx: &mut TestAppContext) {
        let address = Address::new("http://localhost:8080/a b").expect("an address");
        cx.update(|cx| open_address(&address, cx));
        assert_eq!(cx.opened_url().as_deref(), Some(address.as_str()));
    }
}
