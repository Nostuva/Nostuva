use super::fixture::Library;
use crate::aggregate::{
    AggregateError, MemoryAggregateV1, Package, SpaceDescriptorV1, TagDescriptorV1,
    MAX_ENCODED_BYTES,
};

fn minimal() -> MemoryAggregateV1 {
    MemoryAggregateV1 {
        memory: crate::aggregate::MemoryRecord {
            id: "m".into(),
            kind: "note".into(),
            title: None,
            body: Some("b".into()),
            description: None,
            source_url: None,
            source_kind: None,
            payload_json: None,
            is_pinned: false,
            created_at: 1,
            updated_at: 2,
            deleted_at: None,
            date_at: 1,
            date_source: crate::aggregate::DateSource::Saved,
        },
        tags: vec![],
        removed_tags: vec![],
        files: vec![],
        attachments: vec![],
        pdf_annotations: Vec::new(),
        voice: None,
        signals: vec![],
        todo: None,
        task_items: vec![],
        counter: None,
        counter_entries: vec![],
        schedules: vec![],
        reset_events: vec![],
        outgoing_links: vec![],
        space_memberships: vec![],
        space_removals: vec![],
        space_layouts: vec![],
    }
}

fn with_tags(names: &[&str]) -> MemoryAggregateV1 {
    let mut aggregate = minimal();
    aggregate.tags = names
        .iter()
        .map(|name| crate::aggregate::TagRecord::user(*name))
        .collect();
    aggregate
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[test]
fn the_wire_format_is_pinned() {
    let expected = concat!(
        r#"{"format":1,"kind":"memory_aggregate","body":{"memory":{"id":"m","kind":"note","title":null,"#,
        r#""body":"b","description":null,"source_url":null,"source_kind":null,"payload_json":null,"#,
        r#""is_pinned":false,"created_at":1,"updated_at":2,"deleted_at":null,"#,
        r#""date_at":1,"date_source":"saved"},"tags":[],"removed_tags":[],"files":[],"#,
        r#""attachments":[],"voice":null,"signals":[],"todo":null,"task_items":[],"counter":null,"#,
        r#""counter_entries":[],"schedules":[],"reset_events":[],"outgoing_links":[],"#,
        r#""space_memberships":[],"space_layouts":[]}}"#
    );
    assert_eq!(text(&minimal().encode().unwrap()), expected);
    assert_eq!(
        MemoryAggregateV1::decode(expected.as_bytes()).unwrap(),
        minimal()
    );
}

#[test]
fn tag_and_space_descriptors_are_pinned_too() {
    let tag = TagDescriptorV1 {
        tag_key: "book".into(),
        tag_name: "Book".into(),
        color: None,
        icon: Some("i".into()),
        system_behavior: None,
    };
    assert_eq!(
        text(&tag.encode().unwrap()),
        r##"{"format":1,"kind":"tag_descriptor","body":{"tag_key":"book","tag_name":"Book","color":null,"icon":"i","system_behavior":null}}"##
    );
    let space = SpaceDescriptorV1 {
        id: "s".into(),
        name: None,
        slug: "s".into(),
        query_string: String::new(),
        hide_from_dashboard: false,
        backdrop: None,
        icon: None,
        image: None,
        created_at: 1,
        updated_at: 2,
        locked_tags: vec!["b".into(), "a".into()],
    };
    assert_eq!(
        text(&space.encode().unwrap()),
        r#"{"format":1,"kind":"space_descriptor","body":{"id":"s","name":null,"slug":"s","query_string":"","icon":null,"image":null,"created_at":1,"updated_at":2,"locked_tags":["a","b"]}}"#
    );
}

#[test]
fn encoding_does_not_depend_on_input_order() {
    let sorted = with_tags(&["a", "b", "c"]).encode().unwrap();
    assert_eq!(with_tags(&["c", "a", "b"]).encode().unwrap(), sorted);
    assert_eq!(with_tags(&["b", "c", "a"]).encode().unwrap(), sorted);
}

#[test]
fn optional_fields_are_always_written() {
    let bytes = text(&minimal().encode().unwrap());
    for field in [
        "\"title\":null",
        "\"voice\":null",
        "\"counter\":null",
        "\"deleted_at\":null",
    ] {
        assert!(bytes.contains(field), "{field}");
    }
}

#[test]
fn a_missing_optional_field_is_refused() {
    let bytes = text(&minimal().encode().unwrap()).replace("\"title\":null,", "");
    assert!(matches!(
        MemoryAggregateV1::decode(bytes.as_bytes()),
        Err(AggregateError::NotCanonical)
    ));
}

#[test]
fn an_unknown_field_is_refused() {
    let bytes =
        text(&minimal().encode().unwrap()).replace("\"tags\":[]", "\"tags\":[],\"extra\":1");
    assert!(matches!(
        MemoryAggregateV1::decode(bytes.as_bytes()),
        Err(AggregateError::Malformed(_))
    ));
    let bytes = text(&minimal().encode().unwrap()).replace("\"body\":{", "\"extra\":1,\"body\":{");
    assert!(matches!(
        MemoryAggregateV1::decode(bytes.as_bytes()),
        Err(AggregateError::NotCanonical)
    ));
}

#[test]
fn a_newer_format_is_refused_with_both_versions() {
    let bytes = text(&minimal().encode().unwrap()).replace("\"format\":1", "\"format\":2");
    match MemoryAggregateV1::decode(bytes.as_bytes()) {
        Err(AggregateError::UnsupportedFormat {
            found: 2,
            supported: 1,
        }) => {}
        other => panic!("{other:?}"),
    }
    let bytes = text(&minimal().encode().unwrap()).replace("\"format\":1", "\"format\":0");
    assert!(matches!(
        MemoryAggregateV1::decode(bytes.as_bytes()),
        Err(AggregateError::UnsupportedFormat { found: 0, .. })
    ));
}

#[test]
fn a_newer_format_is_refused_even_when_the_body_changed_shape() {
    let bytes = br#"{"format":2,"kind":"memory_aggregate","body":{"anything":["new"]}}"#;
    assert!(matches!(
        MemoryAggregateV1::decode(bytes),
        Err(AggregateError::UnsupportedFormat { found: 2, .. })
    ));
}

#[test]
fn another_package_kind_is_refused() {
    let tag = TagDescriptorV1 {
        tag_key: "t".into(),
        tag_name: "T".into(),
        color: None,
        icon: None,
        system_behavior: None,
    }
    .encode()
    .unwrap();
    assert!(matches!(
        MemoryAggregateV1::decode(&tag),
        Err(AggregateError::WrongKind { .. })
    ));
}

#[test]
fn an_out_of_order_list_is_not_canonical() {
    let sorted = text(&with_tags(&["a", "b"]).encode().unwrap());
    let swapped = sorted.replace(
        r#"{"tag_key":"a","tag_name":null,"added_by":"user","explicit":true,"confidence":null,"source":null},{"tag_key":"b","tag_name":null,"added_by":"user","explicit":true,"confidence":null,"source":null}"#,
        r#"{"tag_key":"b","tag_name":null,"added_by":"user","explicit":true,"confidence":null,"source":null},{"tag_key":"a","tag_name":null,"added_by":"user","explicit":true,"confidence":null,"source":null}"#,
    );
    assert_ne!(sorted, swapped);
    assert!(matches!(
        MemoryAggregateV1::decode(swapped.as_bytes()),
        Err(AggregateError::NotCanonical)
    ));
}

#[test]
fn whitespace_and_trailing_bytes_are_not_canonical() {
    let mut bytes = minimal().encode().unwrap();
    bytes.push(b'\n');
    assert!(matches!(
        MemoryAggregateV1::decode(&bytes),
        Err(AggregateError::Malformed(_) | AggregateError::NotCanonical)
    ));
    let spaced = text(&minimal().encode().unwrap()).replace("\"format\":1,", "\"format\": 1,");
    assert!(matches!(
        MemoryAggregateV1::decode(spaced.as_bytes()),
        Err(AggregateError::NotCanonical)
    ));
}

#[test]
fn garbage_empty_and_oversize_input_is_refused() {
    for input in [&b""[..], b"not json", b"{}", b"[]", b"null", b"\xff\xfe"] {
        assert!(MemoryAggregateV1::decode(input).is_err(), "{input:?}");
    }
    let oversize = vec![b' '; MAX_ENCODED_BYTES + 1];
    assert!(matches!(
        MemoryAggregateV1::decode(&oversize),
        Err(AggregateError::TooLarge { .. })
    ));
}

#[test]
fn truncating_valid_bytes_anywhere_is_refused() {
    let bytes = with_tags(&["a", "b"]).encode().unwrap();
    for cut in (0..bytes.len()).step_by(7) {
        assert!(
            MemoryAggregateV1::decode(&bytes[..cut]).is_err(),
            "cut {cut}"
        );
    }
}

#[test]
fn an_embedding_signal_is_refused() {
    let mut aggregate = minimal();
    aggregate.signals.push(crate::aggregate::SignalRecord {
        id: "s".into(),
        signal_type: "embedding".into(),
        producer: "p".into(),
        confidence: None,
        data_json: "[]".into(),
        version: None,
        created_at: 1,
        colors: vec![],
    });
    assert!(matches!(
        aggregate.encode(),
        Err(AggregateError::Invalid(_))
    ));
}

#[test]
fn dangling_references_are_refused() {
    let mut aggregate = minimal();
    aggregate
        .attachments
        .push(crate::aggregate::AttachmentRecord {
            content_hash: "a".repeat(64),
            position: None,
            created_at: 1,
        });
    assert!(matches!(
        aggregate.encode(),
        Err(AggregateError::Invalid(_))
    ));

    let mut aggregate = minimal();
    aggregate
        .reset_events
        .push(crate::aggregate::ResetEventRecord {
            id: "r".into(),
            target_scope: crate::aggregate::TargetScope::Memory,
            source: crate::aggregate::ResetSource::Manual,
            schedule_id: Some("missing".into()),
            occurrence_id: None,
            reset_at: 1,
            comment: None,
            created_at: 1,
            updated_at: 1,
            tasks: vec![],
        });
    assert!(matches!(
        aggregate.encode(),
        Err(AggregateError::Invalid(_))
    ));
}

#[test]
fn duplicate_keys_and_bad_hashes_are_refused() {
    assert!(matches!(
        with_tags(&["a", "a"]).encode(),
        Err(AggregateError::Invalid(_))
    ));
    let mut aggregate = minimal();
    aggregate.files.push(crate::aggregate::FileRecord {
        content_hash: "../../etc/passwd".into(),
        mime_type: "text/plain".into(),
        byte_size: 1,
        width: None,
        height: None,
        original_name: None,
        created_at: 1,
        thumbnail: None,
    });
    assert!(matches!(
        aggregate.encode(),
        Err(AggregateError::Invalid(_))
    ));
}

#[test]
fn an_unknown_enum_value_is_refused() {
    tauri::async_runtime::block_on(async {
        let library = Library::full().await;
        let bytes = text(&library.read("todo-1").await.unwrap().encode().unwrap())
            .replace("\"state\":\"pending\"", "\"state\":\"exploded\"");
        assert!(matches!(
            MemoryAggregateV1::decode(bytes.as_bytes()),
            Err(AggregateError::Malformed(_))
        ));
    });
}

#[test]
fn out_of_range_calendar_values_are_refused() {
    tauri::async_runtime::block_on(async {
        let library = Library::full().await;
        let mut aggregate = library.read("todo-1").await.unwrap();
        aggregate
            .schedules
            .iter_mut()
            .find(|s| s.id == "sched-reset")
            .unwrap()
            .days[0]
            .weekday = Some(9);
        assert!(matches!(
            aggregate.encode(),
            Err(AggregateError::Invalid(_))
        ));
    });
}

#[test]
fn a_fractional_confidence_survives_decode_and_encode() {
    let mut aggregate = minimal();
    aggregate.signals.push(crate::aggregate::SignalRecord {
        id: "s".into(),
        signal_type: "color_palette".into(),
        producer: "p".into(),
        confidence: Some(0.18390467762947083),
        data_json: "{}".into(),
        version: None,
        created_at: 1,
        colors: vec![],
    });
    let bytes = aggregate.encode().unwrap();
    assert_eq!(MemoryAggregateV1::decode(&bytes).unwrap(), aggregate);
}

fn auto_tag(name: &str, key: &str) -> crate::aggregate::TagRecord {
    crate::aggregate::TagRecord {
        tag_key: key.into(),
        tag_name: Some(name.into()),
        added_by: crate::aggregate::TagOrigin::Auto,
        explicit: false,
        confidence: Some(0.5),
        source: Some("vlm_object".into()),
    }
}

#[test]
fn an_automatic_tag_carries_its_own_spelling_and_it_must_belong_to_the_key() {
    let mut aggregate = minimal();
    aggregate.tags = vec![auto_tag("Harbour", "harbour")];
    let bytes = aggregate.encode().unwrap();
    assert_eq!(MemoryAggregateV1::decode(&bytes).unwrap(), aggregate);

    aggregate.tags = vec![auto_tag("Harbour", "coast")];
    assert!(matches!(
        aggregate.encode(),
        Err(AggregateError::Invalid(_))
    ));
    aggregate.tags[0].tag_name = None;
    assert!(matches!(
        aggregate.encode(),
        Err(AggregateError::Invalid(_))
    ));
}

#[test]
fn a_user_tag_carries_only_its_key() {
    let mut aggregate = with_tags(&["a"]);
    aggregate.tags[0].tag_name = Some("A".into());
    assert!(matches!(
        aggregate.encode(),
        Err(AggregateError::Invalid(_))
    ));
    aggregate.tags[0].tag_name = None;
    aggregate.tags[0].confidence = Some(0.5);
    assert!(matches!(
        aggregate.encode(),
        Err(AggregateError::Invalid(_))
    ));
}

#[test]
fn removed_tags_are_sorted_unique_and_non_empty() {
    let removed = |key: &str| crate::aggregate::RemovedTagRecord {
        tag_key: key.into(),
        removed_at: 1,
    };
    let mut aggregate = minimal();
    aggregate.removed_tags = vec![removed("b"), removed("a")];
    let sorted = text(&aggregate.encode().unwrap());
    assert!(sorted.find("\"tag_key\":\"a\"").unwrap() < sorted.find("\"tag_key\":\"b\"").unwrap());

    aggregate.removed_tags = vec![removed("a"), removed("a")];
    assert!(matches!(
        aggregate.encode(),
        Err(AggregateError::Invalid(_))
    ));
    aggregate.removed_tags = vec![removed("")];
    assert!(matches!(
        aggregate.encode(),
        Err(AggregateError::Invalid(_))
    ));
}
