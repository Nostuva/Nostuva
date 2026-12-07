use super::node::{memory, Node};
use crate::enrichment::persist::{store_color_index, store_signal};
use crate::media::{color::ColorExtractor, ColorPaletteData, Signal, SignalProducer, SignalType};
use crate::sync::versions::{open_conflicts, Received};

async fn save_palette(node: &Node, signal: &Signal) {
    store_signal(&node.pool, signal).await.unwrap();
    let palette: ColorPaletteData = serde_json::from_value(signal.data.clone()).unwrap();
    store_color_index(&node.pool, "m1", &signal.id, &palette)
        .await
        .unwrap();
}

#[tokio::test]
async fn two_devices_computing_the_same_image_palette_do_not_conflict() {
    let alpha = Node::with_note("alpha", "Unchanged words").await;
    alpha
        .exec("UPDATE memories SET type = 'image' WHERE id = 'm1'")
        .await;
    alpha.commit().await;
    let beta = Node::new("beta").await;
    let resource = memory("m1");
    beta.pull_head(&alpha, &resource).await;
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("palette.png");
    image::RgbImage::from_fn(32, 32, |x, y| {
        image::Rgb([(x * 8) as u8, (y * 8) as u8, ((x + y) * 4) as u8])
    })
    .save(&path)
    .unwrap();
    let extractor = ColorExtractor::new();
    let first = extractor
        .produce("m1", path.to_str().unwrap())
        .await
        .unwrap()
        .remove(0);
    let second = extractor
        .produce("m1", path.to_str().unwrap())
        .await
        .unwrap()
        .remove(0);
    assert_eq!(first.data, second.data);
    save_palette(&alpha, &first).await;
    save_palette(&beta, &second).await;
    alpha.commit().await;
    beta.commit().await;

    let received = beta.pull_head(&alpha, &resource).await;

    assert!(
        !matches!(received, Received::Conflict { .. }),
        "{received:?}"
    );
    assert!(open_conflicts(&mut beta.pool.acquire().await.unwrap())
        .await
        .unwrap()
        .is_empty());
}

fn reading(text: &str, id: &str, created_at: i64) -> Signal {
    let mut signal = Signal::new(
        "m1".to_string(),
        SignalType::OCR,
        "local:ocr-test".to_string(),
        serde_json::json!({"text":text}),
    )
    .with_version("test-v1".to_string());
    signal.id = id.to_string();
    signal.created_at = created_at;
    signal
}

async fn no_conflicts(node: &Node) {
    assert!(open_conflicts(&mut node.pool.acquire().await.unwrap())
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn existing_random_signal_ids_and_times_converge_without_rewriting_old_versions() {
    let alpha = Node::with_note("alpha", "Words").await;
    let mut beta = Node::new("beta").await;
    let resource = memory("m1");
    beta.pull_head(&alpha, &resource).await;
    store_signal(&alpha.pool, &reading("Same reading", "old-alpha-id", 100))
        .await
        .unwrap();
    store_signal(&beta.pool, &reading("Same reading", "old-beta-id", 200))
        .await
        .unwrap();
    alpha.commit().await;
    beta.commit().await;
    let alpha_bundle = alpha.bundle(&resource).await;
    let beta_bundle = beta.bundle(&resource).await;

    assert!(matches!(
        beta.pull_head(&alpha, &resource).await,
        Received::AnalysisMerged { .. }
    ));
    beta.restart().await;
    assert_eq!(
        alpha.pull_head(&beta, &resource).await,
        Received::FastForwarded
    );
    assert_eq!(
        alpha.bundle(&resource).await.payload,
        beta.bundle(&resource).await.payload
    );
    assert_eq!(
        alpha
            .bundle_of(&alpha_bundle.header.version_id)
            .await
            .payload,
        alpha_bundle.payload
    );
    assert_eq!(
        beta.bundle_of(&beta_bundle.header.version_id).await.payload,
        beta_bundle.payload
    );
    no_conflicts(&alpha).await;
    no_conflicts(&beta).await;
}

#[tokio::test]
async fn differing_automatic_results_choose_the_same_payload_in_either_receive_order() {
    let alpha = Node::with_note("alpha", "Words").await;
    let beta = Node::new("beta").await;
    let resource = memory("m1");
    beta.pull_head(&alpha, &resource).await;
    store_signal(&alpha.pool, &reading("Alpha reading", "alpha-reading", 100))
        .await
        .unwrap();
    store_signal(&beta.pool, &reading("Beta reading", "beta-reading", 200))
        .await
        .unwrap();
    alpha.commit().await;
    beta.commit().await;
    let a = alpha.bundle(&resource).await;
    let b = beta.bundle(&resource).await;
    let expected = if a.header.content_hash < b.header.content_hash {
        &a.payload
    } else {
        &b.payload
    };

    assert!(matches!(
        alpha.receive(&beta.id, &b).await.unwrap(),
        Received::AnalysisMerged { .. }
    ));
    assert!(matches!(
        beta.receive(&alpha.id, &a).await.unwrap(),
        Received::AnalysisMerged { .. }
    ));
    assert_eq!(&alpha.bundle(&resource).await.payload, expected);
    assert_eq!(&beta.bundle(&resource).await.payload, expected);
    let merged_a = alpha.bundle(&resource).await;
    let merged_b = beta.bundle(&resource).await;
    assert!(!matches!(
        alpha.receive(&beta.id, &merged_b).await.unwrap(),
        Received::Conflict { .. }
    ));
    assert!(!matches!(
        beta.receive(&alpha.id, &merged_a).await.unwrap(),
        Received::Conflict { .. }
    ));
    no_conflicts(&alpha).await;
    no_conflicts(&beta).await;
}

#[tokio::test]
async fn a_person_edit_wins_over_automatic_only_work_in_both_directions() {
    for person_is_remote in [false, true] {
        let alpha = Node::with_note("alpha", "Base words").await;
        let beta = Node::new("beta").await;
        let resource = memory("m1");
        beta.pull_head(&alpha, &resource).await;
        alpha.set_body("m1", "Edited words by person").await;
        store_signal(
            &beta.pool,
            &reading("Automatic output", "old-random-id", 500),
        )
        .await
        .unwrap();
        alpha.commit().await;
        beta.commit().await;
        let (receiver, sender) = if person_is_remote {
            (&beta, &alpha)
        } else {
            (&alpha, &beta)
        };

        assert!(matches!(
            receiver.pull_head(sender, &resource).await,
            Received::AnalysisMerged { .. }
        ));
        assert_eq!(
            receiver.body("m1").await.as_deref(),
            Some("Edited words by person")
        );
        assert_eq!(
            sender.pull_head(receiver, &resource).await,
            Received::FastForwarded
        );
        assert_eq!(
            alpha.bundle(&resource).await.payload,
            beta.bundle(&resource).await.payload
        );
        no_conflicts(&alpha).await;
        no_conflicts(&beta).await;
    }
}

#[tokio::test]
async fn automatic_output_does_not_hide_two_person_edits_or_unknown_signal_edits() {
    for unknown_signal in [false, true] {
        let alpha = Node::with_note("alpha", "Base words").await;
        let beta = Node::new("beta").await;
        let resource = memory("m1");
        beta.pull_head(&alpha, &resource).await;
        if unknown_signal {
            alpha.exec("INSERT INTO memory_signals(id,memory_id,signal_type,producer,data_json) VALUES ('unknown-a','m1','person_annotation','person','{}')").await;
            beta.exec("INSERT INTO memory_signals(id,memory_id,signal_type,producer,data_json) VALUES ('unknown-b','m1','person_annotation','person','{}')").await;
        } else {
            alpha.set_body("m1", "Alpha person edit").await;
            beta.set_body("m1", "Beta person edit").await;
        }
        store_signal(&alpha.pool, &reading("Auto A", "automatic-a", 100))
            .await
            .unwrap();
        store_signal(&beta.pool, &reading("Auto B", "automatic-b", 200))
            .await
            .unwrap();
        alpha.commit().await;
        beta.commit().await;

        assert!(matches!(
            beta.pull_head(&alpha, &resource).await,
            Received::Conflict { .. }
        ));
    }
}

#[tokio::test]
async fn newer_link_capture_adopts_over_local_analysis_without_replacing_the_queued_baseline() {
    use crate::links::{model::LinkDetails, store};
    let alpha = Node::with_note("alpha", "Person body").await;
    let payload = serde_json::to_string(&LinkDetails::default()).unwrap();
    sqlx::query("UPDATE memories SET type = 'link', source_url = 'https://example.com/', payload_json = $1 WHERE id = 'm1'")
        .bind(&payload).execute(&alpha.pool).await.unwrap();
    alpha.commit().await;
    let beta = Node::new("beta").await;
    let resource = memory("m1");
    beta.pull_head(&alpha, &resource).await;
    let queued = store::request_capture(&beta.pool, "m1")
        .await
        .unwrap()
        .job
        .unwrap();
    store_signal(&beta.pool, &reading("Automatic output", "old-reading", 500))
        .await
        .unwrap();
    let newer = serde_json::to_string(&LinkDetails {
        captured_at: Some(2000),
        fetched_at: Some(1900),
        ..Default::default()
    })
    .unwrap();
    sqlx::query("UPDATE memories SET payload_json = $1, updated_at = 2000 WHERE id = 'm1'")
        .bind(&newer)
        .execute(&alpha.pool)
        .await
        .unwrap();
    alpha.commit().await;
    beta.commit().await;

    let received = beta.pull_head(&alpha, &resource).await;
    assert!(
        matches!(received, Received::AnalysisMerged { apply: true, .. }),
        "{received:?}"
    );
    let after = store::get(&beta.pool, "m1").await.unwrap();
    let after_job = after.job.unwrap();
    assert_eq!(after.details.captured_at, Some(2000));
    assert_eq!(after_job.job_id, queued.job_id);
    assert_eq!(after_job.fetch_generation, queued.fetch_generation);
    assert_eq!(after_job.capture_generation, queued.capture_generation);
    let baseline: String = sqlx::query_scalar(
        "SELECT expected_details_json FROM link_capture_jobs WHERE memory_id = 'm1'",
    )
    .fetch_one(&beta.pool)
    .await
    .unwrap();
    assert_eq!(baseline, payload);
    assert_eq!(beta.body("m1").await.as_deref(), Some("Person body"));
    no_conflicts(&beta).await;
}

#[tokio::test]
async fn an_edit_that_returns_to_an_old_value_is_still_a_person_edit() {
    let alpha = Node::with_note("alpha", "Old value").await;
    let beta = Node::new("beta").await;
    let resource = memory("m1");
    beta.pull_head(&alpha, &resource).await;
    alpha.set_body("m1", "Shared current value").await;
    alpha.commit().await;
    beta.pull_head(&alpha, &resource).await;
    alpha.set_body("m1", "Old value").await;
    beta.set_body("m1", "Different person edit").await;
    store_signal(&alpha.pool, &reading("Auto A", "auto-a", 100))
        .await
        .unwrap();
    store_signal(&beta.pool, &reading("Auto B", "auto-b", 200))
        .await
        .unwrap();
    alpha.commit().await;
    beta.commit().await;

    assert!(matches!(
        beta.pull_head(&alpha, &resource).await,
        Received::Conflict { .. }
    ));
}

async fn add_history(
    node: &Node,
    count: usize,
    extra_parent: Option<crate::sync::versions::VersionHeader>,
) {
    use crate::sync::versions::{store, VersionHeader};
    let resource = memory("m1");
    let bundle = node.bundle(&resource).await;
    let mut parent = bundle.header;
    let mut transaction = node.pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    for _ in 0..count {
        let mut parents = vec![&parent];
        if let Some(extra) = &extra_parent {
            parents.push(extra);
        }
        let next =
            VersionHeader::successor(&node.id, &resource, &parents, parent.content_hash.clone());
        store::insert_header(&mut transaction, &next).await.unwrap();
        parent = next;
    }
    store::insert_payload(
        &mut transaction,
        &parent.version_id,
        bundle.payload.as_ref().unwrap(),
    )
    .await
    .unwrap();
    store::set_local_head(&mut transaction, &resource, &parent.version_id)
        .await
        .unwrap();
    transaction.commit().await.unwrap();
}

#[tokio::test]
async fn a_missing_intermediate_ancestor_cannot_turn_a_person_revert_into_automatic_work() {
    let alpha = Node::with_note("alpha", "Old value").await;
    let beta = Node::new("beta").await;
    let resource = memory("m1");
    let root = alpha.head(&resource).await.unwrap();
    beta.pull_head(&alpha, &resource).await;
    alpha.set_body("m1", "Shared current value").await;
    alpha.commit().await;
    beta.pull_head(&alpha, &resource).await;
    alpha.set_body("m1", "Old value").await;
    alpha.commit().await;
    beta.set_body("m1", "Other person edit").await;
    beta.commit().await;
    let unknown = beta.head_id(&resource).await;
    assert!(
        crate::sync::versions::load_header(&mut alpha.pool.acquire().await.unwrap(), &unknown)
            .await
            .unwrap()
            .is_none()
    );
    add_history(&beta, 1, Some(root)).await;

    assert!(matches!(
        alpha.pull_head(&beta, &resource).await,
        Received::Conflict { .. }
    ));
    assert_eq!(alpha.body("m1").await.as_deref(), Some("Old value"));
}

#[tokio::test]
async fn pruned_common_base_payload_keeps_a_conflict() {
    let alpha = Node::with_note("alpha", "Base words").await;
    let beta = Node::new("beta").await;
    let resource = memory("m1");
    let base = alpha.head_id(&resource).await;
    beta.pull_head(&alpha, &resource).await;
    store_signal(
        &alpha.pool,
        &reading("Automatic output", "old-reading", 500),
    )
    .await
    .unwrap();
    alpha.commit().await;
    beta.set_body("m1", "Person edit").await;
    beta.commit().await;
    sqlx::query("DELETE FROM sync_version_payloads WHERE version_id = $1")
        .bind(base)
        .execute(&alpha.pool)
        .await
        .unwrap();

    assert!(matches!(
        alpha.pull_head(&beta, &resource).await,
        Received::Conflict { .. }
    ));
    assert_eq!(alpha.body("m1").await.as_deref(), Some("Base words"));
}

#[tokio::test]
async fn ancestry_over_the_comparison_bound_keeps_a_conflict() {
    let alpha = Node::with_note("alpha", "Base words").await;
    let beta = Node::new("beta").await;
    let resource = memory("m1");
    beta.pull_head(&alpha, &resource).await;
    add_history(&alpha, 1025, None).await;
    beta.set_body("m1", "Person edit").await;
    beta.commit().await;

    assert!(matches!(
        alpha.pull_head(&beta, &resource).await,
        Received::Conflict { .. }
    ));
    assert_eq!(alpha.body("m1").await.as_deref(), Some("Base words"));
}

async fn remember(node: &Node, bundle: &crate::sync::versions::VersionBundle) {
    use crate::sync::versions::store;
    let mut transaction = node.pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    store::insert_header(&mut transaction, &bundle.header)
        .await
        .unwrap();
    store::insert_payload(
        &mut transaction,
        &bundle.header.version_id,
        bundle.payload.as_ref().unwrap(),
    )
    .await
    .unwrap();
    transaction.commit().await.unwrap();
}

#[tokio::test]
async fn matching_only_one_of_two_maximal_bases_keeps_a_person_edit_conflict() {
    let alpha = Node::with_note("alpha", "Base words").await;
    let beta = Node::new("beta").await;
    let resource = memory("m1");
    beta.pull_head(&alpha, &resource).await;
    alpha.set_body("m1", "Value A").await;
    beta.set_body("m1", "Value B").await;
    alpha.commit().await;
    beta.commit().await;
    let a = alpha.bundle(&resource).await;
    let b = beta.bundle(&resource).await;
    remember(&alpha, &b).await;
    remember(&beta, &a).await;
    add_history(&alpha, 1, Some(b.header)).await;
    beta.set_body("m1", "Value C").await;
    beta.commit().await;
    remember(&alpha, &beta.bundle(&resource).await).await;
    add_history(&beta, 1, Some(a.header)).await;

    let received = alpha.pull_head(&beta, &resource).await;

    assert!(
        matches!(received, Received::Conflict { .. }),
        "{received:?}"
    );
    assert_eq!(alpha.body("m1").await.as_deref(), Some("Value A"));
}
