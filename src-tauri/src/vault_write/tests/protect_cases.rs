use super::lab::{Lab, KINDS};
use crate::commands::spaces::protect::tests::fixture::{
    cheap_kdf, World, HEX_SPACE_ID, VAULT_PASSWORD,
};
use crate::commands::spaces::protect::{protect_space, ProtectError, ProtectRequest};
use crate::sync::versions::DeviceId;

#[tokio::test]
async fn protecting_an_ordinary_space_seals_every_kind_and_leaves_no_plaintext() {
    let lab = Lab::protected().await;

    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "before unlock"
    );
    assert_eq!(
        lab.world
            .count(&format!(
                "SELECT COUNT(*) FROM spaces WHERE id = '{HEX_SPACE_ID}'"
            ))
            .await,
        0
    );
    assert_eq!(
        lab.world.count("SELECT COUNT(*) FROM vault_spaces").await,
        1
    );
    let session = lab.unlock().await;
    for kind in KINDS {
        let projected = session.projection.get(&lab.memory_id(kind)).unwrap();
        assert_eq!(projected.aggregate.memory.kind, kind);
    }
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "while unlocked"
    );
    lab.sessions.release_all();
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "after relock"
    );
}

#[tokio::test]
async fn protecting_a_space_that_does_not_exist_is_refused() {
    let lab = Lab::protected().await;

    let result = protect_space(
        &lab.world.pool,
        &lab.world.dirs,
        ProtectRequest {
            space_id: "no-such-space".to_string(),
            password: VAULT_PASSWORD.to_string(),
            device: lab.device.clone(),
            kdf: cheap_kdf(),
        },
    )
    .await;

    assert!(matches!(result, Err(ProtectError::UnknownSpace(_))));
}
