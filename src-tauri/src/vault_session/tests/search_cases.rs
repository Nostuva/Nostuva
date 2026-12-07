use super::world::Fixture;
use crate::commands::spaces::protect::tests::fixture::s;
use crate::vault_session::Session;

fn ids(session: &Session, query: &str) -> Vec<String> {
    session
        .projection
        .search(query)
        .into_iter()
        .map(|(memory, _)| memory.aggregate.memory.id.clone())
        .collect()
}

#[tokio::test]
async fn every_kind_is_found_by_its_own_title() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    for (kind, title) in [
        ("image", "image-memory-title"),
        ("video", "video-memory-title"),
        ("file", "file-memory-title"),
        ("link", "link-memory-title"),
        ("voice", "voice-title"),
        ("todo", "todo-title"),
        ("counter", "counter-title"),
        ("note", "title"),
    ] {
        let expected = fixture.memory_id_of_kind(kind);
        let found = ids(&session, &format!("\"{}\"", s(title)));
        assert!(found.contains(&expected), "{kind}: {found:?}");
    }
}

#[tokio::test]
async fn text_from_children_and_media_metadata_is_searchable() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let cases = [
        ("note", s("body")),
        ("note", s("description")),
        ("note", s("source-url")),
        ("todo", s("task-text")),
        ("todo", s("task-comment")),
        ("todo", s("custom-title")),
        ("counter", s("counter-note")),
        ("voice", s("transcript")),
        ("voice", s("ocr-text")),
        ("link", s("link-url")),
        ("image", s("image-memory-description")),
        ("image", s("hximage-name")),
    ];
    for (kind, term) in cases {
        let found = ids(&session, &format!("\"{term}\""));
        assert!(
            found.contains(&fixture.memory_id_of_kind(kind)),
            "{kind} was not found by {term}: {found:?}"
        );
    }
}

#[tokio::test]
async fn terms_are_anded_and_phrases_keep_their_order() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let note = fixture.memory_id_of_kind("note");
    assert!(ids(&session, &format!("{} {}", s("title"), s("description"))).contains(&note));
    assert!(ids(&session, &format!("\"{}\" nosuchword", s("title"))).is_empty());
    assert!(ids(&session, "\"title sentinel\"").is_empty());
}

#[tokio::test]
async fn a_tag_block_finds_user_and_automatic_tags_from_one_set() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let note = fixture.memory_id_of_kind("note");
    let voice = fixture.memory_id_of_kind("voice");
    let by_user_tag = ids(&session, &format!("#{}", s("user-tag")));
    assert_eq!(by_user_tag, vec![note.clone()]);
    assert!(ids(&session, &format!("#{} zzz", s("user-tag"))).is_empty());
    assert!(ids(&session, &format!("#{}", s("auto-tag"))).contains(&voice));
    assert!(ids(&session, &format!("#{}", s("auto-tag").to_uppercase())).contains(&voice));
    assert!(ids(&session, &format!("#{}", s("no-such-tag"))).is_empty());
}

#[tokio::test]
async fn the_old_auto_namespace_is_an_ordinary_tag_name_that_matches_nothing() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    assert!(ids(&session, &format!("#auto:{}", s("auto-tag"))).is_empty());
}

#[tokio::test]
async fn a_type_block_filters_by_kind_and_by_attachment_mime() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let image = fixture.memory_id_of_kind("image");
    let file = fixture.memory_id_of_kind("file");
    let voice = fixture.memory_id_of_kind("voice");
    assert_eq!(ids(&session, "type:image"), vec![image.clone()]);
    assert_eq!(ids(&session, "type:photo"), vec![image.clone()]);
    assert_eq!(ids(&session, "type:file"), vec![file.clone()]);
    let by_pdf = ids(&session, "type:pdf");
    assert!(by_pdf.contains(&file));
    assert!(!by_pdf.contains(&image));
    assert!(by_pdf.contains(&fixture.memory_id_of_kind("note")));
    assert_eq!(ids(&session, "type:voice"), vec![voice.clone()]);
    assert_eq!(ids(&session, "type:audio"), vec![voice]);
    assert!(ids(&session, "type:image type:file").is_empty());
}

#[tokio::test]
async fn a_type_block_combines_with_words_and_tags() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let image = fixture.memory_id_of_kind("image");
    let word = s("image-memory-title");
    assert_eq!(ids(&session, &format!("type:image, {word}")), vec![image]);
    assert!(ids(&session, &format!("type:file, {word}")).is_empty());
    assert!(ids(&session, &format!("type:image, #{}", s("user-tag"))).is_empty());
}

#[tokio::test]
async fn negated_blocks_exclude_by_tag_type_and_word() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let note = fixture.memory_id_of_kind("note");
    let image = fixture.memory_id_of_kind("image");
    let voice = fixture.memory_id_of_kind("voice");
    assert!(!ids(&session, &format!("-#{}", s("user-tag"))).contains(&note));
    assert!(ids(&session, &format!("-#{}", s("user-tag"))).contains(&voice));
    assert!(!ids(&session, "-type:image").contains(&image));
    assert!(ids(&session, "-type:image").contains(&note));

    let word = s("description");
    assert!(ids(&session, &word).contains(&note));
    assert!(!ids(&session, &format!("{}, -{word}", s("title"))).contains(&note));
    let partial = &word[..word.len() - 3];
    assert!(!ids(&session, &format!("{}, -{partial}", s("title"))).contains(&note));
    assert!(ids(&session, &format!("{}, -\"{partial}\"", s("title"))).contains(&note));
}

#[tokio::test]
async fn date_and_has_blocks_filter_only_vault_memories() {
    use chrono::{Local, TimeZone};
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let note = fixture.memory_id_of_kind("note");
    let record = &session.projection.get(&note).unwrap().aggregate.memory;
    let date = Local.timestamp_millis_opt(record.date_at).single().unwrap();
    let matching = format!("@{}, type:note, -has:tasks", date.format("%Y-%m-%d"));
    assert!(session.projection.search_text(&matching).ignored.is_empty());
    assert!(ids(&session, &matching).contains(&note));
    assert!(!ids(&session, &format!("@1800, {}", s("title"))).contains(&note));
    assert!(!ids(&session, &format!("has:tasks, {}", s("title"))).contains(&note));
    assert!(!ids(&session, &format!("has:open-tasks, {}", s("title"))).contains(&note));
    assert!(!ids(&session, &format!("has:repeat, {}", s("title"))).contains(&note));
}

#[tokio::test]
async fn only_invalid_blocks_find_nothing_and_say_why() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    for query in ["@2022-02-31", "has:nonsense", "type:nonsense"] {
        let found = session.projection.search_text(query);
        assert!(found.hits.is_empty(), "{query}");
        assert_eq!(found.ignored.len(), 1, "{query}");
    }
}

#[tokio::test]
async fn blank_unknown_and_diacritic_queries_behave() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    assert!(ids(&session, "").is_empty());
    assert!(ids(&session, "   ").is_empty());
    assert!(ids(&session, "doesnotexistanywhere").is_empty());
    let note = fixture.memory_id_of_kind("note");
    assert!(ids(&session, &s("TITLE").to_uppercase()).contains(&note));
}

#[tokio::test]
async fn a_bare_partial_word_finds_the_memory_and_a_quoted_one_stays_exact() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let note = fixture.memory_id_of_kind("note");
    let word = s("description");
    let partial = &word[..word.len() - 3];
    assert!(ids(&session, partial).contains(&note));
    assert!(ids(&session, &partial.to_uppercase()).contains(&note));
    assert!(!ids(&session, &format!("\"{partial}\"")).contains(&note));
    assert!(ids(&session, &format!("\"{word}\"")).contains(&note));
    assert!(ids(&session, &format!("{partial}zz")).is_empty());
}

#[tokio::test]
async fn every_bare_word_completes_and_the_exact_word_ranks_first() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let note = fixture.memory_id_of_kind("note");
    assert!(ids(&session, &format!("{} descr", s("title"))).contains(&note));

    let score_of = |query: &str| {
        session
            .projection
            .search(query)
            .into_iter()
            .find(|(memory, _)| memory.aggregate.memory.id == note)
            .map(|(_, score)| score)
            .expect("the note is found")
    };
    assert!(score_of(&s("description")) > score_of(&s("descri")));
}

#[tokio::test]
async fn words_without_letters_are_skipped_like_before() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let note = fixture.memory_id_of_kind("note");
    let (title, description) = (s("title"), s("description"));
    for query in [
        format!("{title} & {description}"),
        format!("{title} \u{2014} {description}"),
        format!("{title} &"),
        format!("{title}, &"),
        format!("& {title}"),
        format!("#{} &", s("user-tag")),
    ] {
        assert!(ids(&session, &query).contains(&note), "{query}");
    }
    let image = fixture.memory_id_of_kind("image");
    assert_eq!(ids(&session, "type:image &"), vec![image]);
    for query in ["&", "& \u{2014}", "\"&\""] {
        assert!(ids(&session, query).is_empty(), "{query}");
    }
}

#[tokio::test]
async fn a_repeated_invalid_filter_is_reported_once() {
    let fixture = Fixture::sealed().await;
    let session = fixture.unlock().await;

    let found = session
        .projection
        .search_text("type:banana, type:banana, has:bad, has:bad");
    let ignored: Vec<&str> = found
        .ignored
        .iter()
        .map(|block| block.text.as_str())
        .collect();
    assert_eq!(ignored, ["type:banana", "has:bad"]);
}
