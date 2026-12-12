use tauri::Url;

/// The hosts that are muse.ai itself. Native permissions are granted only here,
/// never to a sign in partner that happens to be allowlisted for navigation.
pub const MUSE_HOSTS: &[&str] = &["muse.ai"];

/// Hosts allowed inside the window. The sign in flow may need one more; add it
/// narrowly here and record why in CHANGELOG.md.
pub const ALLOWED_HOSTS: &[&str] = &[
    "muse.ai",
    // Meta account sign in. facebook.com comes from the blocked origin in the
    // 0.1.0 log; meta.com and instagram.com are the account pages the same flow
    // can reach after the Facebook step. See CHANGELOG.md, 0.1.1.
    "facebook.com",
    "meta.com",
    "instagram.com",
];

pub fn is_allowed_host(host: &str) -> bool {
    host_is_in(host, ALLOWED_HOSTS)
}

/// True only for muse.ai itself, however it is prefixed or cased.
pub fn is_muse_host(host: &str) -> bool {
    host_is_in(host, MUSE_HOSTS)
}

fn host_is_in(host: &str, hosts: &[&str]) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    hosts
        .iter()
        .any(|allowed| host == *allowed || host.ends_with(&format!(".{allowed}")))
}

pub fn is_allowed(url: &Url) -> bool {
    matches!(url.scheme(), "https" | "http")
        && url.host_str().map(is_allowed_host).unwrap_or_default()
}

/// The local page shown when muse.ai cannot load at all. Served by Tauri's asset
/// protocol on Windows, which is http rather than https by default.
pub const OFFLINE_PAGE: &str = "http://tauri.localhost/offline.html";

/// Scheme and host only. Never the path, never the query, never anything typed.
pub fn origin_label(url: &Url) -> String {
    match (url.scheme(), url.host_str()) {
        (scheme, Some(host)) => format!("{scheme}://{host}"),
        (scheme, None) => scheme.to_string(),
    }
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
    fn meta_sign_in_hosts_are_allowed() {
        assert!(is_allowed(&parse("https://www.facebook.com")));
        assert!(is_allowed(&parse("https://accounts.meta.com")));
        assert!(is_allowed(&parse("https://www.instagram.com")));
        assert!(is_allowed(&parse("https://facebook.com/dialog/oauth")));
    }

    #[test]
    fn meta_lookalike_hosts_are_blocked() {
        assert!(!is_allowed(&parse("https://facebook.com.example.com")));
        assert!(!is_allowed(&parse("https://notfacebook.com")));
        assert!(!is_allowed(&parse("https://meta.com.example.com")));
        assert!(!is_allowed(&parse("https://notinstagram.com")));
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
