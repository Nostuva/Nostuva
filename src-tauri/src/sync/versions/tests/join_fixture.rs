use super::node::{apply_bundle, device, Node};
use crate::aggregate::{MemoryAggregateV1, Package};
use crate::sync::capture::ReceiveTransaction;
use crate::sync::versions::{payload::content_hash, store, VersionBundle, VersionHeader};

pub fn changed(source: &VersionBundle, body: Option<&str>, reading: Option<&str>) -> Vec<u8> {
    let mut package = MemoryAggregateV1::decode(source.payload.as_ref().unwrap()).unwrap();
    if let Some(body) = body {
        package.memory.body = Some(body.to_string());
    }
    if let Some(text) = reading {
        package.signals.clear();
        package.signals.push(crate::aggregate::SignalRecord {
            id: format!("reading-{text}"),
            signal_type: "ocr".to_string(),
            producer: "local:join-test".to_string(),
            confidence: None,
            data_json: serde_json::json!({"text": text}).to_string(),
            version: Some("test-v1".to_string()),
            created_at: 100,
            colors: vec![],
        });
    }
    package.encode().unwrap()
}

pub fn event(
    source: &VersionBundle,
    name: &str,
    parents: &[&VersionBundle],
    body: Option<&str>,
    reading: Option<&str>,
) -> VersionBundle {
    let payload = changed(source, body, reading);
    VersionBundle {
        header: VersionHeader::successor(
            &device(name),
            &source.header.resource,
            &parents
                .iter()
                .map(|parent| &parent.header)
                .collect::<Vec<_>>(),
            Some(content_hash(&payload)),
        ),
        payload: Some(payload),
    }
}

pub fn joined(winner: &VersionBundle, other: &VersionBundle) -> VersionBundle {
    VersionBundle {
        header: winner.header.joined_with(&other.header).unwrap(),
        payload: winner.payload.clone(),
    }
}

pub fn renamed(source: &VersionBundle, id: &str) -> VersionBundle {
    let mut bundle = source.clone();
    bundle.header.version_id = id.to_string();
    bundle
}

pub async fn remember(node: &Node, bundles: &[&VersionBundle]) {
    let mut tx = node.pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
    for bundle in bundles {
        if store::load_header(&mut tx, &bundle.header.version_id)
            .await
            .unwrap()
            .is_none()
        {
            store::insert_header(&mut tx, &bundle.header).await.unwrap();
        }
        if let Some(bytes) = &bundle.payload {
            store::insert_payload(&mut tx, &bundle.header.version_id, bytes)
                .await
                .unwrap();
        }
    }
    tx.commit().await.unwrap();
}

pub async fn install(node: &Node, bundle: &VersionBundle) {
    remember(node, &[bundle]).await;
    let mut tx = ReceiveTransaction::begin(&node.pool, &[bundle.header.resource.clone()])
        .await
        .unwrap();
    apply_bundle(tx.connection(), bundle).await;
    store::set_local_head(
        tx.connection(),
        &bundle.header.resource,
        &bundle.header.version_id,
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
}
