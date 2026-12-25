//! The page of the app a screen is compared with: the address the app starts at, followed by the
//! route of the screen. A route comes from a file somebody wrote, so it must not lead the browser
//! to another host or out of the path of the address.
//!
//! No refusal repeats the address, or a route after its path: both can hold a secret.

use crate::core::error::DfwError;
use crate::tools::tracking::plain;

const SCHEMES: [&str; 2] = ["http://", "https://"];

/// `--url`: the address the app starts at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Base {
    /// Scheme, host and port.
    origin: String,
    /// The path without a slash at its end; empty for the root.
    path: String,
}

impl Base {
    pub fn parse(url: &str) -> Result<Base, DfwError> {
        let bad = |what: &str| {
            DfwError::new(format!(
                "--url must be the address the app starts at, like http://localhost:3000: {what}."
            ))
        };
        let scheme = SCHEMES.iter().find(|scheme| {
            let start = url.get(..scheme.len());
            start.is_some_and(|start| start.eq_ignore_ascii_case(scheme))
        });
        let Some(scheme) = scheme else {
            return Err(bad("it starts with http:// or https://"));
        };
        let rest = &url[scheme.len()..];
        if rest.contains(['?', '#']) {
            return Err(bad(
                "it has no query and no fragment (give them with --route)",
            ));
        }
        let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        if host.contains('@') {
            return Err(bad("it has no user and no password"));
        }
        if !is_host(host) {
            return Err(bad("its host or port cannot be read"));
        }
        let path = path.trim_end_matches('/');
        if !path.is_empty() && odd_path(path).is_some() {
            return Err(bad(
                "its path has no \"..\", \"//\", backslash or line break",
            ));
        }
        Ok(Base {
            origin: format!("{scheme}{host}"),
            path: path.to_string(),
        })
    }

    /// The page of the screen `id` at `route`.
    pub fn page(&self, id: &str, route: &str) -> Result<Address, DfwError> {
        let end = route.find(['?', '#']).unwrap_or(route.len());
        let (path, rest) = route.split_at(end);
        let refuse = |why: &str| {
            Err(DfwError::new(format!(
                "The route {path:?} of the screen \"{id}\" {why}. Give the page to compare with --route <path>, one screen at a time."
            )))
        };
        if let Some(why) = odd_path(path) {
            return refuse(why);
        }
        if !plain(rest) {
            return refuse("is followed by a control or an invisible character");
        }
        // An app that routes behind `#` has its placeholders there.
        let fragment = rest.split_once('#').map_or("", |(_, fragment)| fragment);
        if has_placeholder(path) || has_placeholder(fragment) {
            return refuse("has a placeholder");
        }
        Ok(Address {
            url: format!("{}{}{route}", self.origin, self.path),
            shown: format!("{}{}{path}", self.origin, self.path),
            route: path.to_string(),
        })
    }
}

/// A page of the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    /// What the browser opens. It can hold a secret in its query: never print or store it.
    pub url: String,
    /// The same without query and fragment.
    pub shown: String,
    /// The path of the route alone.
    pub route: String,
}

/// A host with or without a port, `[::1]` for IPv6.
fn is_host(text: &str) -> bool {
    let (host, port) = match text.strip_prefix('[') {
        Some(rest) => match rest.split_once(']') {
            Some((host, port)) if host.contains(':') => {
                let good = |c: char| c.is_ascii_hexdigit() || c == ':' || c == '.';
                if !host.chars().all(good) {
                    return false;
                }
                (host, port)
            }
            _ => return false,
        },
        None => {
            let (host, port) = text.split_at(text.find(':').unwrap_or(text.len()));
            if !host
                .chars()
                .all(|c| c.is_alphanumeric() || "-._".contains(c))
            {
                return false;
            }
            (host, port)
        }
    };
    let good_port = port.is_empty()
        || port
            .strip_prefix(':')
            .is_some_and(|p| p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok());
    !host.is_empty() && good_port
}

/// Why a path could lead elsewhere. The browser reads `\` as `/`, drops a tab or a line break,
/// takes `//` at the start for a host, and `%2e` for a dot.
fn odd_path(path: &str) -> Option<&'static str> {
    if !path.starts_with('/') {
        return Some("does not start with \"/\"");
    }
    if path.starts_with("//") {
        return Some("starts with \"//\", which names another host");
    }
    if path.contains('\\') || !plain(path) {
        return Some("has a backslash, or a control or an invisible character");
    }
    let up = |part: &str| part.to_ascii_lowercase().replace("%2e", ".") == "..";
    path.split('/')
        .any(up)
        .then_some("has a part \"..\", which leads out of the app")
}

/// `:id`, `[id]`, `{id}` or `*`: the route names many pages, not one.
fn has_placeholder(path: &str) -> bool {
    let named = |part: &str| {
        let name = part.strip_prefix(':');
        name.is_some_and(|name| name.starts_with(|c: char| c.is_alphabetic() || c == '_'))
    };
    path.contains(['[', ']', '{', '}', '*']) || path.split('/').any(named)
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "http://localhost:3000";
    const SECRET: &str = "s3cret";

    fn url(base: &str, route: &str) -> Result<String, String> {
        let page = Base::parse(base).and_then(|base| base.page("cart", route));
        page.map(|page| page.url)
            .map_err(|err| err.message().to_string())
    }

    #[test]
    fn the_route_follows_the_address() {
        for (base, route, want) in [
            (APP, "/", "http://localhost:3000/"),
            ("http://a.example/", "/list", "http://a.example/list"),
            (
                "HTTPS://a.example/shop/",
                "/cart/",
                "https://a.example/shop/cart/",
            ),
            (
                "http://[::1]:80/x",
                "/a?tab=1#b",
                "http://[::1]:80/x/a?tab=1#b",
            ),
            (APP, "/#/cart", "http://localhost:3000/#/cart"),
            (APP, "/a..b/c:d/.x", "http://localhost:3000/a..b/c:d/.x"),
            (
                APP,
                "/list?ids=*&next=/../x",
                "http://localhost:3000/list?ids=*&next=/../x",
            ),
            ("http://bücher.example", "/é", "http://bücher.example/é"),
        ] {
            assert_eq!(url(base, route).as_deref(), Ok(want), "{base} {route}");
        }
        let page = Base::parse("http://a.example/shop").unwrap();
        let page = page.page("cart", "/cart?key=s3cret#top").unwrap();
        assert_eq!(page.shown, "http://a.example/shop/cart");
        assert_eq!(page.route, "/cart");
    }

    #[test]
    fn an_address_that_is_none_is_refused_and_not_repeated() {
        for base in [
            "",
            "localhost:3000",
            "file:///etc/s3cret",
            "javascript:s3cret",
            "http://",
            "http:///s3cret",
            "http://user:s3cret@localhost/",
            "http://localhost:3000@s3cret.example",
            "http://localhost/?token=s3cret",
            "http://localhost/#s3cret",
            "http://localhost\\s3cret",
            "http://local host/s3cret",
            "http://localhost:99999/s3cret",
            "http://localhost:+80/s3cret",
            "http://localhost:s3cret",
            "http://[::1/s3cret",
            "http://[s3cret]/",
            "http://localhost/../s3cret",
            "http://localhost//s3cret",
            "http://localhost/\ns3cret",
        ] {
            let why = url(base, "/").unwrap_err();
            assert!(
                why.starts_with("--url") && !why.contains(SECRET),
                "{base}: {why}"
            );
        }
    }

    #[test]
    fn a_route_that_leads_elsewhere_is_refused() {
        for route in [
            "",
            "cart",
            "//evil.example/x",
            "https://evil.example/",
            "/\\evil.example",
            "\\\\evil.example",
            "/\t/evil.example",
            "/a\nb",
            "/../admin",
            "/a/..",
            "/a/%2e%2E/b",
            "/a/.%2e",
            "/a?x\n",
            "/a\u{202e}b",
            "/a#\u{2066}",
        ] {
            let why = url("http://localhost/shop", route).unwrap_err();
            assert!(why.contains("\"cart\"") && why.contains("--route"), "{why}");
        }
        let why = url(APP, "/../x?key=s3cret").unwrap_err();
        assert!(!why.contains(SECRET), "{why}");
    }

    #[test]
    fn a_route_with_a_placeholder_names_no_page() {
        for route in [
            "/orders/:id",
            "/o/[id]",
            "/o/{id}/x",
            "/files/*",
            "/#/orders/:id",
        ] {
            let why = url(APP, route).unwrap_err();
            assert!(why.contains("placeholder"), "{why}");
        }
    }
}
