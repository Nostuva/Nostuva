use reqwest::Url;
use scraper::Html;

use crate::extract::{
    bounded_text, first_text, metadata, microdata, nonempty, select, visible_text,
};
use crate::PageDetails;

pub(crate) fn populate(url: &Url, document: &Html, details: &mut PageDetails) {
    let host = url.host_str().unwrap_or("");
    let path: Vec<_> = url
        .path_segments()
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect();
    match host {
        "github.com" | "www.github.com" if path.len() == 2 => github(document, details),
        "store.steampowered.com"
            if path.first() == Some(&"app") && path.get(1).is_some_and(|id| numeric(id)) =>
        {
            steam(document, details)
        }
        "myanimelist.net" | "www.myanimelist.net"
            if matches!(path.first(), Some(&"anime") | Some(&"manga"))
                && path.get(1).is_some_and(|id| numeric(id)) =>
        {
            mal(document, details)
        }
        _ if (host == "wikipedia.org" || host.ends_with(".wikipedia.org"))
            && path.first() == Some(&"wiki") =>
        {
            wikipedia(document, details)
        }
        _ => {}
    }
}

fn numeric(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|value| value.is_ascii_digit())
}

fn put(details: &mut PageDetails, key: &str, value: Option<String>) {
    if let Some(value) = value.and_then(|text| nonempty(&text)) {
        details
            .fields
            .insert(key.to_string(), bounded_text(&value, 1024));
    }
}

fn github(document: &Html, details: &mut PageDetails) {
    let repository = metadata(document, &["octolytics-dimension-repository_nwo"]);
    if repository.is_none() {
        return;
    }
    details.site = Some("github".to_string());
    let owner = repository
        .as_deref()
        .and_then(|text| text.split_once('/').map(|(owner, _)| owner.to_string()));
    put(details, "repository", repository);
    put(details, "owner", owner);
    put(
        details,
        "stars",
        first_text(document, "#repo-stars-counter-star"),
    );
    put(
        details,
        "forks",
        first_text(document, "#repo-network-counter"),
    );
    let languages = document
        .select(&select("[itemprop=programmingLanguage]"))
        .filter_map(|element| nonempty(&visible_text(element)))
        .collect::<Vec<_>>()
        .join(", ");
    put(details, "languages", nonempty(&languages));
    put(
        details,
        "license",
        first_text(
            document,
            "a[href$='/LICENSE'], a[href$='/LICENSE.md'], a[href$='/LICENSE.txt']",
        ),
    );
}

fn steam(document: &Html, details: &mut PageDetails) {
    if first_text(document, ".apphub_AppName").is_none() {
        return;
    }
    details.site = Some("steam".to_string());
    put(details, "name", first_text(document, ".apphub_AppName"));
    put(
        details,
        "release_date",
        first_text(document, ".release_date .date"),
    );
    put(
        details,
        "developer",
        first_text(document, "#developers_list"),
    );
    put(
        details,
        "review",
        first_text(document, ".user_reviews_summary_row .game_review_summary"),
    );
    put(
        details,
        "review_count",
        first_text(document, ".user_reviews_summary_row .responsive_hidden"),
    );
    let genres = document
        .select(&select(".glance_tags .app_tag"))
        .filter_map(|element| nonempty(&visible_text(element)))
        .filter(|text| text != "+")
        .take(12)
        .collect::<Vec<_>>()
        .join(", ");
    put(details, "tags", nonempty(&genres));
}

fn mal(document: &Html, details: &mut PageDetails) {
    if first_text(document, "h1.title-name, h1 [itemprop=name]").is_none() {
        return;
    }
    details.site = Some("myanimelist".to_string());
    put(
        details,
        "name",
        first_text(document, "h1.title-name, h1 [itemprop=name]"),
    );
    put(details, "score", microdata(document, "ratingValue"));
    put(details, "rating_count", microdata(document, "ratingCount"));
    let labels = [
        ("Type:", "type"),
        ("Episodes:", "episodes"),
        ("Chapters:", "chapters"),
        ("Status:", "status"),
        ("Aired:", "aired"),
        ("Published:", "published"),
        ("Genres:", "genres"),
        ("Genre:", "genres"),
    ];
    for element in document.select(&select(".spaceit_pad")) {
        let text = visible_text(element);
        for (label, key) in labels {
            if let Some(value) = text.strip_prefix(label) {
                put(details, key, nonempty(value));
            }
        }
    }
}

fn wikipedia(document: &Html, details: &mut PageDetails) {
    if first_text(document, "#firstHeading").is_none() {
        return;
    }
    details.site = Some("wikipedia".to_string());
    put(details, "name", first_text(document, "#firstHeading"));
    put(
        details,
        "language",
        document
            .select(&select("html[lang]"))
            .next()
            .and_then(|element| element.value().attr("lang"))
            .and_then(nonempty),
    );
    put(
        details,
        "excerpt",
        first_text(document, "#mw-content-text .mw-parser-output > p"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract;

    #[test]
    fn four_sites_use_only_present_page_fields() {
        let fixtures = [
            (
                "https://github.com/rust-lang/rust",
                r#"<meta name="octolytics-dimension-repository_nwo" content="rust-lang/rust"><span id="repo-stars-counter-star">100k</span><span itemprop="programmingLanguage">Rust</span>"#,
                "github",
                "stars",
                "100k",
            ),
            (
                "https://store.steampowered.com/app/10/",
                r#"<div class="apphub_AppName">Game</div><div class="release_date"><div class="date">1 Jan 2000</div></div>"#,
                "steam",
                "release_date",
                "1 Jan 2000",
            ),
            (
                "https://myanimelist.net/anime/1/",
                r#"<h1 class="title-name">Anime</h1><span itemprop="ratingValue">8.7</span><div class="spaceit_pad"><span>Episodes:</span> 26</div>"#,
                "myanimelist",
                "episodes",
                "26",
            ),
            (
                "https://en.wikipedia.org/wiki/Rust",
                r#"<html lang="en"><h1 id="firstHeading">Rust</h1><div id="mw-content-text"><div class="mw-parser-output"><p>Article excerpt.</p></div></div></html>"#,
                "wikipedia",
                "excerpt",
                "Article excerpt.",
            ),
        ];
        for (url, html, site, field, value) in fixtures {
            let details = extract(&Url::parse(url).unwrap(), html).unwrap();
            assert_eq!(details.site.as_deref(), Some(site));
            assert_eq!(details.fields.get(field).map(String::as_str), Some(value));
            assert!(!details.fields.contains_key("missing"));
        }
    }

    #[test]
    fn host_lookalikes_and_walls_do_not_get_special_fields() {
        for url in [
            "https://github.com.evil.test/a/b",
            "https://github.com/a/b",
            "https://store.steampowered.com/app/10/",
        ] {
            let details = extract(&Url::parse(url).unwrap(), "<h1>Sign in</h1>").unwrap();
            assert!(details.site.is_none());
            assert!(details.fields.is_empty());
        }
    }

    #[test]
    fn fork_owner_comes_from_the_page_repository() {
        let details = extract(&Url::parse("https://github.com/alice/rust").unwrap(), r#"<meta name="octolytics-dimension-repository_nwo" content="alice/rust"><meta name="octolytics-dimension-repository_network_root_nwo" content="rust-lang/rust">"#).unwrap();
        assert_eq!(
            details.fields.get("owner").map(String::as_str),
            Some("alice")
        );
    }
}
