use super::node::{device, memory, Node};
use crate::sync::versions::{peer_heads, record_peer_acknowledged, record_peer_holds, Received};

#[tokio::test]
async fn nothing_is_owed_to_a_peer_that_sent_us_the_version() {
    let alpha = Node::with_note("alpha", "first").await;
    let beta = Node::new("beta").await;
    beta.pull_head(&alpha, &memory("m1")).await;

    assert!(beta.owed_memories(&alpha.id).await.is_empty());
}

#[tokio::test]
async fn a_new_peer_is_owed_every_head_until_it_acknowledges() {
    let alpha = Node::with_note("alpha", "first").await;
    alpha.add_note("m2", "second").await;
    alpha.commit().await;
    let gamma = device("gamma");

    let owed = alpha.owed_memories(&gamma).await;
    assert_eq!(owed.len(), 2);
    assert!(owed.iter().all(|bundle| bundle.payload.is_some()));

    let mut conn = alpha.pool.acquire().await.unwrap();
    record_peer_acknowledged(&mut conn, &gamma, &owed[0].header.version_id)
        .await
        .unwrap();
    drop(conn);
    let still_owed = alpha.owed_memories(&gamma).await;
    assert_eq!(still_owed.len(), 1);
    assert_eq!(still_owed[0].header.version_id, owed[1].header.version_id);
}

#[tokio::test]
async fn three_devices_track_each_peers_heads_independently() {
    let alpha = Node::with_note("alpha", "first").await;
    let beta = Node::new("beta").await;
    let gamma = Node::new("gamma").await;
    let m1 = memory("m1");
    beta.pull_head(&alpha, &m1).await;
    gamma.pull_head(&alpha, &m1).await;

    beta.set_body("m1", "beta edit").await;
    beta.commit().await;
    assert_eq!(alpha.pull_head(&beta, &m1).await, Received::FastForwarded);

    assert!(alpha.owed_memories(&beta.id).await.is_empty());
    let owed_to_gamma = alpha.owed_memories(&gamma.id).await;
    assert_eq!(owed_to_gamma.len(), 1);
    assert_eq!(owed_to_gamma[0].header.version_id, beta.head_id(&m1).await);

    assert_eq!(
        gamma.receive(&alpha.id, &owed_to_gamma[0]).await.unwrap(),
        Received::FastForwarded
    );
    record_peer_acknowledged(
        &mut alpha.pool.acquire().await.unwrap(),
        &gamma.id,
        &beta.head_id(&m1).await,
    )
    .await
    .unwrap();
    assert!(alpha.owed_memories(&gamma.id).await.is_empty());
    assert_eq!(gamma.body("m1").await.as_deref(), Some("beta edit"));
}

#[tokio::test]
async fn peer_heads_keep_only_the_newest_of_a_chain_and_ignore_older_news() {
    let alpha = Node::with_note("alpha", "first").await;
    let m1 = memory("m1");
    let first = alpha.head(&m1).await.unwrap();
    alpha.set_body("m1", "second").await;
    alpha.commit().await;
    let second = alpha.head(&m1).await.unwrap();
    let peer = device("beta");
    let mut conn = alpha.pool.acquire().await.unwrap();

    record_peer_holds(&mut conn, &peer, &first).await.unwrap();
    record_peer_holds(&mut conn, &peer, &second).await.unwrap();
    record_peer_holds(&mut conn, &peer, &first).await.unwrap();

    let held = peer_heads(&mut conn, &peer, &m1).await.unwrap();
    assert_eq!(held.len(), 1);
    assert_eq!(held[0].version_id, second.version_id);
}

#[tokio::test]
async fn acknowledging_a_concurrent_branch_keeps_both_peer_heads() {
    let alpha = Node::with_note("alpha", "base").await;
    let beta = Node::new("beta").await;
    let m1 = memory("m1");
    beta.pull_head(&alpha, &m1).await;
    alpha.set_body("m1", "alpha edit").await;
    beta.set_body("m1", "beta edit").await;
    alpha.commit().await;
    beta.commit().await;
    beta.pull_head(&alpha, &m1).await;
    alpha.pull_head(&beta, &m1).await;

    let beta_head = beta.head_id(&m1).await;
    let mut at_beta = beta.pool.acquire().await.unwrap();
    assert_eq!(
        peer_heads(&mut at_beta, &alpha.id, &m1)
            .await
            .unwrap()
            .len(),
        1
    );
    drop(at_beta);
    assert_eq!(
        beta.owed_memories(&alpha.id).await.len(),
        1,
        "alpha has not acknowledged beta's branch yet"
    );
    let mut at_beta = beta.pool.acquire().await.unwrap();
    record_peer_acknowledged(&mut at_beta, &alpha.id, &beta_head)
        .await
        .unwrap();
    assert_eq!(
        peer_heads(&mut at_beta, &alpha.id, &m1)
            .await
            .unwrap()
            .len(),
        2
    );
    drop(at_beta);
    assert!(beta.owed_memories(&alpha.id).await.is_empty());
}
