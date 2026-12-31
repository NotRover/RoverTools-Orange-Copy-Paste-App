//! Which copied links are worth offering a reminder for.

use reqwest::Url;

/// A host and what the user calls the site. Matches the host itself and its
/// subdomains (`www.`, `m.`, `vm.`), never a host that only ends the same way.
const SITES: &[(&str, &str)] = &[
    ("instagram.com", "Instagram"),
    ("instagr.am", "Instagram"),
    ("facebook.com", "Facebook"),
    ("fb.com", "Facebook"),
    ("fb.watch", "Facebook"),
    ("tiktok.com", "TikTok"),
    ("youtube.com", "YouTube"),
    ("youtu.be", "YouTube"),
    ("x.com", "X"),
    ("twitter.com", "X"),
    ("linkedin.com", "LinkedIn"),
    ("lnkd.in", "LinkedIn"),
    ("threads.net", "Threads"),
    ("threads.com", "Threads"),
    ("pinterest.com", "Pinterest"),
    ("pin.it", "Pinterest"),
    ("reddit.com", "Reddit"),
    ("redd.it", "Reddit"),
    ("snapchat.com", "Snapchat"),
    ("twitch.tv", "Twitch"),
    ("vimeo.com", "Vimeo"),
];

/// Longer than any share link. A copy past this is not worth parsing.
const MAX_LINK_LEN: usize = 2048;

/// `text` as a web address, if that is all it is.
pub fn parse(text: &str) -> Option<Url> {
    let text = text.trim();
    if text.is_empty() || text.len() > MAX_LINK_LEN || text.contains(char::is_whitespace) {
        return None;
    }
    let url = Url::parse(text).ok()?;
    (matches!(url.scheme(), "http" | "https") && url.host_str().is_some()).then_some(url)
}

fn known_site(url: &Url) -> Option<&'static str> {
    let host = url.host_str()?;
    SITES.iter().find_map(|(domain, name)| {
        let rest = host.strip_suffix(domain)?;
        (rest.is_empty() || rest.ends_with('.')).then_some(*name)
    })
}

/// What to call the site a link is on: its name, or its host.
pub fn site_name(link: &str) -> String {
    let Some(url) = parse(link) else {
        return "Link".into();
    };
    match known_site(&url) {
        Some(name) => name.into(),
        None => {
            let host = url.host_str().unwrap_or("Link");
            host.strip_prefix("www.").unwrap_or(host).into()
        }
    }
}

/// The link in a copy that should get the offer: the whole copy is one link,
/// on a site above, to something on it rather than to its front page.
pub fn offered(text: &str) -> Option<String> {
    let url = parse(text)?;
    known_site(&url)?;
    let front_page = url.path() == "/" && url.query().is_none();
    (!front_page).then(|| url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_to_posts_are_offered() {
        for link in [
            "https://www.instagram.com/reel/C8abc/?igsh=1",
            "https://vm.tiktok.com/ZM123/",
            "https://www.facebook.com/watch/?v=1",
            "https://fb.watch/abc/",
            "  https://youtu.be/abc\n",
            "https://X.com/someone/status/1",
        ] {
            assert!(offered(link).is_some(), "{link}");
        }
    }

    #[test]
    fn anything_else_is_not() {
        for text in [
            "",
            "instagram",
            "look at https://www.instagram.com/reel/C8abc/",
            "https://www.instagram.com/",
            "https://example.com/reel/1",
            "https://notinstagram.com/reel/1",
            "https://instagram.com.evil.example/reel/1",
            "javascript:alert(1)",
            "file:///C:/instagram.com/a",
        ] {
            assert!(offered(text).is_none(), "{text}");
        }
        assert!(offered(&format!("https://x.com/{}", "a".repeat(MAX_LINK_LEN))).is_none());
    }

    #[test]
    fn a_site_is_called_by_its_name_or_its_host() {
        assert_eq!(site_name("https://m.facebook.com/story"), "Facebook");
        assert_eq!(site_name("https://www.example.com/a"), "example.com");
    }
}
