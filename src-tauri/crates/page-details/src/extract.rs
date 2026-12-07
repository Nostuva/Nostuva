use reqwest::Url;
use scraper::{ElementRef, Html, Selector};
use serde_json::Value;

use crate::{sites, validate_url, PageDetails, MAX_HTML_BYTES, MAX_TEXT_CHARS};

pub fn extract(url: &Url, html: &str) -> Result<PageDetails, String> {
    if html.len() > MAX_HTML_BYTES {
        return Err("Page HTML exceeds size limit".to_string());
    }
    extract_decoded(url, html)
}

pub(crate) fn extract_decoded(url: &Url, html: &str) -> Result<PageDetails, String> {
    validate_url(url.as_str())?;
    let document = Html::parse_document(html);
    let structured = structured_data(&document);
    let base = first_attr(&document, "base[href]", "href")
        .and_then(|value| resource_url(url, &value))
        .and_then(|value| Url::parse(&value).ok())
        .unwrap_or_else(|| url.clone());
    let title = metadata(&document, &["og:title", "twitter:title"])
        .or_else(|| json_text(&structured, &["headline", "name"]))
        .or_else(|| microdata(&document, "headline"))
        .or_else(|| microdata(&document, "name"))
        .or_else(|| {
            document
                .select(&select("title"))
                .find_map(|element| nonempty(&element.text().collect::<String>()))
        });
    let description = metadata(
        &document,
        &["og:description", "twitter:description", "description"],
    )
    .or_else(|| json_text(&structured, &["description"]))
    .or_else(|| microdata(&document, "description"));
    let image = metadata(
        &document,
        &[
            "og:image:secure_url",
            "og:image",
            "twitter:image",
            "twitter:image:src",
        ],
    )
    .or_else(|| json_image(&structured))
    .or_else(|| microdata(&document, "image"));
    let icon = icon(&document);
    let mut details = PageDetails {
        url: url.as_str().to_string(),
        title: title.map(|text| bounded_text(&text, 512)),
        description: description.map(|text| bounded_text(&text, 4096)),
        main_image_url: image.and_then(|value| resource_url(&base, &value)),
        icon_url: icon.and_then(|value| resource_url(&base, &value)),
        readable_text: readable_text(&document),
        ..PageDetails::default()
    };
    if details.readable_text.is_empty() {
        details.readable_text = json_text(&structured, &["articleBody"])
            .map(|text| bounded_text(&text, MAX_TEXT_CHARS))
            .unwrap_or_default();
    }
    let original = details.title.clone();
    sites::populate(url, &document, &mut details);
    details.title = details.title.map(|title| {
        crate::title::clean(
            url,
            &title,
            metadata(&document, &["og:site_name"]).as_deref(),
        )
    });
    if original != details.title {
        details.original_title = original;
    }
    Ok(details)
}

pub(crate) fn select(value: &str) -> Selector {
    Selector::parse(value).expect("Static page selector must be valid")
}

pub(crate) fn first_text(document: &Html, selector: &str) -> Option<String> {
    document
        .select(&select(selector))
        .find_map(|element| nonempty(&visible_text(element)))
}

fn first_attr(document: &Html, selector: &str, attr: &str) -> Option<String> {
    document
        .select(&select(selector))
        .find_map(|element| element.value().attr(attr).and_then(nonempty))
}

pub(crate) fn metadata(document: &Html, names: &[&str]) -> Option<String> {
    for name in names {
        for element in document.select(&select("meta[content]")) {
            let value = element.value();
            if value
                .attr("property")
                .or_else(|| value.attr("name"))
                .is_some_and(|key| key.eq_ignore_ascii_case(name))
            {
                if let Some(text) = value.attr("content").and_then(nonempty) {
                    return Some(text);
                }
            }
        }
    }
    None
}

pub(crate) fn microdata(document: &Html, property: &str) -> Option<String> {
    document.select(&select("[itemprop]")).find_map(|element| {
        if element
            .ancestors()
            .filter_map(ElementRef::wrap)
            .any(|ancestor| {
                ancestor.value().attr("itemtype").is_some_and(|types| {
                    types.split_whitespace().any(|kind| {
                        matches!(
                            kind.rsplit('/').next(),
                            Some("Person" | "Organization" | "BreadcrumbList")
                        )
                    })
                })
            })
        {
            return None;
        }
        if !element
            .value()
            .attr("itemprop")?
            .split_whitespace()
            .any(|value| value == property)
        {
            return None;
        }
        element
            .value()
            .attr("content")
            .or_else(|| element.value().attr("src"))
            .or_else(|| element.value().attr("href"))
            .and_then(nonempty)
            .or_else(|| nonempty(&visible_text(element)))
    })
}

fn icon(document: &Html) -> Option<String> {
    let icons: Vec<_> = document.select(&select("link[rel][href]")).collect();
    for relation in ["icon", "apple-touch-icon"] {
        if let Some(href) = icons.iter().find_map(|element| {
            element
                .value()
                .attr("rel")?
                .split_whitespace()
                .any(|value| value.eq_ignore_ascii_case(relation))
                .then(|| element.value().attr("href").and_then(nonempty))
                .flatten()
        }) {
            return Some(href);
        }
    }
    None
}

fn structured_data(document: &Html) -> Vec<Value> {
    let mut values = Vec::new();
    for element in document.select(&select("script[type]")) {
        if !element
            .value()
            .attr("type")
            .is_some_and(|value| value.eq_ignore_ascii_case("application/ld+json"))
        {
            continue;
        }
        if let Ok(value) = serde_json::from_str::<Value>(&element.text().collect::<String>()) {
            flatten_structured(value, &mut values);
        }
    }
    values.sort_by_key(|value| {
        let rank = |kind: &str| match kind {
            "Article" | "NewsArticle" | "BlogPosting" | "TechArticle" | "ScholarlyArticle" => 0,
            "WebPage" | "SoftwareSourceCode" | "VideoGame" | "TVSeries" | "Movie" | "Product" => 1,
            _ => 2,
        };
        structured_types(value)
            .into_iter()
            .map(rank)
            .min()
            .unwrap_or(2)
    });
    values.retain(|value| {
        structured_types(value).into_iter().any(|kind| {
            !matches!(
                kind,
                "Organization" | "Person" | "BreadcrumbList" | "ListItem" | "WebSite"
            )
        })
    });
    values
}

fn structured_types(value: &Value) -> Vec<&str> {
    match value.get("@type") {
        Some(Value::String(kind)) => vec![kind.as_str()],
        Some(Value::Array(kinds)) => kinds.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn flatten_structured(value: Value, values: &mut Vec<Value>) {
    match value {
        Value::Array(items) => {
            for item in items {
                flatten_structured(item, values);
            }
        }
        Value::Object(mut object) => {
            if let Some(graph) = object.remove("@graph") {
                flatten_structured(graph, values);
            }
            values.push(Value::Object(object));
        }
        _ => {}
    }
}

fn json_text(values: &[Value], keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(text) = values
            .iter()
            .find_map(|value| value.get(key)?.as_str().and_then(nonempty))
        {
            return Some(text);
        }
    }
    None
}

fn json_image(values: &[Value]) -> Option<String> {
    values
        .iter()
        .find_map(|value| image_value(value.get("image")?))
}

fn image_value(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => nonempty(text),
        Value::Array(items) => items.iter().find_map(image_value),
        Value::Object(object) => object
            .get("url")
            .or_else(|| object.get("contentUrl"))
            .and_then(image_value),
        _ => None,
    }
}

pub(crate) fn resource_url(base: &Url, value: &str) -> Option<String> {
    let url = base.join(value.trim()).ok()?;
    validate_url(url.as_str()).ok().map(|url| url.to_string())
}

fn readable_text(document: &Html) -> String {
    for selector in ["article, main, [role=main]", "body"] {
        let text = document
            .select(&select(selector))
            .map(visible_text)
            .max_by_key(String::len)
            .unwrap_or_default();
        if !text.is_empty() {
            return bounded_text(&text, MAX_TEXT_CHARS);
        }
    }
    String::new()
}

pub(crate) fn visible_text(root: ElementRef<'_>) -> String {
    if root.ancestors().filter_map(ElementRef::wrap).any(hidden) {
        return String::new();
    }
    let mut output = String::new();
    let mut pending = vec![*root];
    while let Some(node) = pending.pop() {
        if ElementRef::wrap(node).is_some_and(hidden) {
            continue;
        }
        let Some(text) = node.value().as_text() else {
            pending.extend(node.children().rev());
            continue;
        };
        for word in text.split_whitespace() {
            if !output.is_empty() {
                output.push(' ');
            }
            output.push_str(word);
            if output.len() > MAX_TEXT_CHARS * 4 {
                return bounded_text(&output, MAX_TEXT_CHARS);
            }
        }
    }
    output
}

fn hidden(element: ElementRef<'_>) -> bool {
    let value = element.value();
    matches!(
        value.name(),
        "script"
            | "style"
            | "noscript"
            | "template"
            | "nav"
            | "footer"
            | "aside"
            | "form"
            | "button"
            | "svg"
            | "head"
    ) || value.attr("hidden").is_some()
        || value.attr("class").is_some_and(|classes| {
            classes.split_whitespace().any(|class| {
                class == "mw-editsection" || (value.name() == "sup" && class == "reference")
            })
        })
        || value
            .attr("aria-hidden")
            .is_some_and(|text| text.eq_ignore_ascii_case("true"))
        || value.attr("style").is_some_and(|style| {
            let normalized: String = style
                .chars()
                .filter(|value| !value.is_whitespace())
                .collect();
            let normalized = normalized.to_ascii_lowercase();
            normalized.contains("display:none") || normalized.contains("visibility:hidden")
        })
}

pub(crate) fn nonempty(text: &str) -> Option<String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

pub(crate) fn bounded_text(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(html: &str) -> PageDetails {
        extract(&Url::parse("https://example.org/a/page").unwrap(), html).unwrap()
    }

    #[test]
    fn prioritizes_page_metadata_and_resolves_declared_resources() {
        let details = page(
            r#"<title>Fallback</title><meta property="og:title" content="Page &amp; title">
            <meta name="twitter:description" content="Card details"><meta property="og:image" content="../image.jpg">
            <link rel="shortcut icon" href="/favicon.png"><main>Readable <b>words</b><script>secret</script></main>"#,
        );
        assert_eq!(details.title.as_deref(), Some("Page & title"));
        assert_eq!(details.description.as_deref(), Some("Card details"));
        assert_eq!(
            details.main_image_url.as_deref(),
            Some("https://example.org/image.jpg")
        );
        assert_eq!(
            details.icon_url.as_deref(),
            Some("https://example.org/favicon.png")
        );
        assert_eq!(details.readable_text, "Readable words");
    }

    #[test]
    fn reads_json_ld_graph_without_confusing_publisher_with_article() {
        let details = page(
            r#"<script type="application/ld+json">{"@graph":[
            {"@type":"Organization","name":"Publisher"},
            {"@type":"Article","headline":"Article","description":"Description","image":{"url":"/photo.jpg"},"articleBody":"Embedded words"}]}</script>"#,
        );
        assert_eq!(details.title.as_deref(), Some("Article"));
        assert_eq!(details.readable_text, "Embedded words");
        assert_eq!(
            details.main_image_url.as_deref(),
            Some("https://example.org/photo.jpg")
        );
    }

    #[test]
    fn microdata_works_and_hidden_navigation_does_not_enter_readable_text() {
        let details = page(
            r#"<meta itemprop="name" content="Product"><meta itemprop="description" content="Details">
            <main><nav>Navigation</nav><p>Keep this text</p><p hidden>Secret</p>
            <p aria-hidden="true">Hidden</p><div style="display: none">Invisible</div><footer>Cookies</footer></main>"#,
        );
        assert_eq!(details.title.as_deref(), Some("Product"));
        assert_eq!(details.description.as_deref(), Some("Details"));
        assert_eq!(details.readable_text, "Keep this text");
    }

    #[test]
    fn rejects_unsafe_resources_and_leaves_missing_fields_empty() {
        let details = page(
            r#"<meta property="og:image" content="data:image/png;base64,a"><link rel="icon" href="file:///secret">"#,
        );
        assert!(details.main_image_url.is_none());
        assert!(details.icon_url.is_none());
        assert!(details.title.is_none());
        assert!(details.fields.is_empty());
    }

    #[test]
    fn skips_author_microdata_and_accepts_array_json_types() {
        let details = page(
            r#"<title>Post</title><div itemscope itemtype="https://schema.org/Person"><span itemprop="name">Alice</span><img itemprop="image" src="/avatar.png"></div>"#,
        );
        assert_eq!(details.title.as_deref(), Some("Post"));
        assert!(details.main_image_url.is_none());
        let details = page(
            r#"<script type="application/ld+json">{"@type":["NewsArticle"],"headline":"Article title"}</script>"#,
        );
        assert_eq!(details.title.as_deref(), Some("Article title"));
    }

    #[test]
    fn decoded_multibyte_text_has_its_own_bounded_output() {
        let html = format!("<main>{}</main>", "あ".repeat(750_000));
        assert!(html.len() > MAX_HTML_BYTES);
        let details = extract_decoded(&Url::parse("https://example.org").unwrap(), &html).unwrap();
        assert_eq!(details.readable_text.chars().count(), MAX_TEXT_CHARS);
        assert!(extract(&Url::parse("https://example.org").unwrap(), &html).is_err());
    }

    #[test]
    fn keeps_documentation_cross_references_and_omits_footnote_markers() {
        let details = page(
            r##"<main><p>See <a class="reference internal" href="#t">the tutorial</a> first.<sup class="reference">[1]</sup></p></main>"##,
        );
        assert_eq!(details.readable_text, "See the tutorial first.");
    }
}
