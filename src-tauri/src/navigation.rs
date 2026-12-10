use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;
use tauri::Url;

/// Hosts allowed inside the window. The sign in flow may need one more; add it
/// narrowly here and record why in CHANGELOG.md.
pub const ALLOWED_HOSTS: &[&str] = &["muse.ai"];

pub fn is_allowed_host(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    ALLOWED_HOSTS
        .iter()
        .any(|allowed| host == *allowed || host.ends_with(&format!(".{allowed}")))
}

pub fn is_allowed(url: &Url) -> bool {
    matches!(url.scheme(), "https" | "http")
        && url
            .host_str()
            .map(is_allowed_host)
            .unwrap_or_default()
}

/// Scheme and host only. Never the path, never the query, never anything typed.
pub fn origin_label(url: &Url) -> String {
    match (url.scheme(), url.host_str()) {
        (scheme, Some(host)) => format!("{scheme}://{host}"),
        (scheme, None) => scheme.to_string(),
    }
}

/// A cheap reachability probe before the window is created, so a machine with no
/// network gets the offline page instead of a blank WebView.
pub fn start_url_reachable(host: &str) -> bool {
    let target = format!("{host}:443");
    let Ok(addresses) = target.to_socket_addrs() else {
        log::warn!("could not resolve {host}");
        return false;
    };
    addresses
        .take(3)
        .any(|address| TcpStream::connect_timeout(&address, Duration::from_secs(3)).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(value: &str) -> Url {
        value.parse().expect("valid url")
    }

    #[test]
    fn muse_hosts_are_allowed() {
        assert!(is_allowed(&parse("https://muse.ai")));
        assert!(is_allowed(&parse("https://www.muse.ai/chat")));
        assert!(is_allowed(&parse("https://app.muse.ai/auth?next=/")));
        assert!(is_allowed(&parse("http://muse.ai")));
    }

    #[test]
    fn lookalike_hosts_are_blocked() {
        assert!(!is_allowed(&parse("https://muse.ai.example.com")));
        assert!(!is_allowed(&parse("https://notmuse.ai")));
        assert!(!is_allowed(&parse("https://example.com/muse.ai")));
        assert!(!is_allowed(&parse("https://muse.ai.example")));
    }

    #[test]
    fn non_web_schemes_are_blocked() {
        assert!(!is_allowed(&parse("file:///C:/Windows/System32/cmd.exe")));
        assert!(!is_allowed(&parse("ms-settings:privacy")));
    }

    #[test]
    fn logged_origin_never_contains_a_path_or_query() {
        let url = parse("https://accounts.example.com/signin?email=samer%40example.com");
        assert_eq!(origin_label(&url), "https://accounts.example.com");
        let url = parse("https://muse.ai/chat?draft=secret");
        assert_eq!(origin_label(&url), "https://muse.ai");
    }
}
