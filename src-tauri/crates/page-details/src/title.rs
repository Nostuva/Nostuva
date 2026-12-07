use reqwest::Url;

pub(crate) fn clean(url: &Url, title: &str, declared_site: Option<&str>) -> String {
    let host = url.host_str().unwrap_or_default();
    let known: &[&str] = match host {
        "github.com" | "www.github.com" => &["GitHub"],
        "store.steampowered.com" => &["Steam"],
        "myanimelist.net" | "www.myanimelist.net" => &["MyAnimeList.net", "MyAnimeList"],
        host if host == "wikipedia.org" || host.ends_with(".wikipedia.org") => &["Wikipedia"],
        _ => &[],
    };
    let mut result = title.trim();
    for site in known.iter().copied().chain(declared_site) {
        if site.is_empty() || site.len() > 100 {
            continue;
        }
        for separator in [" | ", " - ", " — ", " – ", " · "] {
            let suffix = format!("{separator}{site}");
            if result.len() > suffix.len()
                && result.is_char_boundary(result.len() - suffix.len())
                && result[result.len() - suffix.len()..].eq_ignore_ascii_case(&suffix)
            {
                result = result[..result.len() - suffix.len()].trim();
            }
        }
    }
    if matches!(host, "github.com" | "www.github.com") {
        if let Some(bare) = result
            .strip_prefix("GitHub - ")
            .filter(|bare| !bare.is_empty())
        {
            result = bare.trim();
        }
    }
    if host == "store.steampowered.com" {
        if let Some(bare) = result
            .strip_suffix(" on Steam")
            .filter(|bare| !bare.is_empty())
        {
            result = bare.trim();
        }
    }
    result.to_string()
}

#[cfg(test)]
mod tests {
    use crate::extract;

    #[test]
    fn site_suffixes_are_removed_and_originals_retained() {
        for (url, title, expected) in [
            (
                "https://store.steampowered.com/app/123",
                "Portal 2 on Steam",
                "Portal 2",
            ),
            (
                "https://en.wikipedia.org/wiki/Rust",
                "Rust - Wikipedia",
                "Rust",
            ),
            (
                "https://github.com/owner/repo",
                "owner/repo · GitHub",
                "owner/repo",
            ),
            (
                "https://github.com/sveltejs/svelte",
                "GitHub - sveltejs/svelte: web development for the rest of us",
                "sveltejs/svelte: web development for the rest of us",
            ),
            ("https://example.com", "An article | Example", "An article"),
        ] {
            let html =
                format!("<title>{title}</title><meta property='og:site_name' content='Example'>");
            let page = extract(&reqwest::Url::parse(url).unwrap(), &html).unwrap();
            assert_eq!(page.title.as_deref(), Some(expected));
            assert_eq!(page.original_title.as_deref(), Some(title));
        }
    }

    #[test]
    fn content_names_and_unicode_remain_whole() {
        for title in [
            "Why Steam matters",
            "Steam",
            "Cities - Skylines",
            "Rust on Steam",
            "한글界",
        ] {
            let page = extract(
                &reqwest::Url::parse("https://example.com").unwrap(),
                &format!("<title>{title}</title>"),
            )
            .unwrap();
            assert_eq!(page.title.as_deref(), Some(title));
            assert!(page.original_title.is_none());
        }
    }
}
