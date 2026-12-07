use super::commit::Prepared;
use crate::sync::versions::DeviceId;
use crate::vault::{seal_profile, SealedProfile, UnlockedSpace};
use crate::vault_session::{latest_profile, SessionResult};

pub(super) fn prepare_profile(
    key: &UnlockedSpace,
    device: &DeviceId,
    previous: &SealedProfile,
    profile: &mut SealedProfile,
    prepared: &mut Prepared,
) -> SessionResult<()> {
    profile.space.updated_at = super::now_ms().max(profile.space.updated_at);
    profile.record_revision(device, Some(previous))?;
    if profile.private_membership.is_some() {
        prepared.private_spaces.insert(key.space_id().to_hex());
    }
    prepared.blobs.push(seal_profile(key, profile)?.bytes);
    Ok(())
}

pub(super) fn remember_move_out(
    key: &UnlockedSpace,
    device: &DeviceId,
    previous: &SealedProfile,
    pairs: &[(String, String)],
    prepared: &mut Prepared,
) -> SessionResult<()> {
    if !previous.automatic {
        return Ok(());
    }
    let mut profile = previous.clone();
    let state = profile.private_membership.get_or_insert_default();
    for (_, new_id) in pairs {
        state.removed.insert(new_id.clone());
    }
    prepare_profile(key, device, previous, &mut profile, prepared)
}

pub async fn keep_automatic_member(
    ctx: &super::WriteContext<'_>,
    sessions: &crate::vault_session::Sessions,
    space_id: &str,
    epoch: Option<crate::vault_session::SessionEpoch>,
    memory_id: &str,
) -> SessionResult<()> {
    let open = super::save::open_write(sessions, space_id, epoch).await?;
    let memory = open
        .session
        .projection
        .get(memory_id)
        .ok_or(crate::vault_session::SessionError::NotFound("memory"))?;
    let hash = crate::automatic_spaces::protected::fingerprint(&memory.aggregate)?;
    let mut prepared = Prepared::empty();
    {
        let mut conn = ctx.pool.acquire().await?;
        let mut profile = latest_profile(&mut conn, &open.key).await?;
        if !profile.automatic {
            return Err(super::seal::invalid("This is not an automatic space"));
        }
        let previous = profile.clone();
        profile
            .private_membership
            .get_or_insert_default()
            .kept
            .entry(memory_id.to_string())
            .or_default()
            .insert(hash);
        prepare_profile(
            &open.key,
            ctx.device,
            &previous,
            &mut profile,
            &mut prepared,
        )?;
    }
    super::save::write_and_advance(ctx, sessions, &open.session, prepared, |_| {
        super::save::Change::memories(Vec::new(), Vec::new())
    })
    .await?;
    Ok(())
}

pub async fn save_automatic_query(
    ctx: &super::WriteContext<'_>,
    sessions: &crate::vault_session::Sessions,
    space_id: &str,
    epoch: crate::vault_session::SessionEpoch,
    query: crate::automatic_spaces::query::SpaceQuery,
) -> SessionResult<()> {
    use super::commit::{begin_immediate, settle, store};
    use super::profile::advance_profile;
    use super::save::open_write;
    use crate::automatic_spaces::query::SavedQuery;

    let query = query
        .pin(&chrono::Local::now())
        .map_err(|_| super::seal::invalid("Invalid protected search"))?;
    if query.blocks.is_empty() {
        return Err(super::seal::invalid("Add a search term to this Space"));
    }

    let session = sessions.get(space_id, Some(epoch))?;
    let mut automatic = session.automatic_check().await;
    let open = open_write(sessions, space_id, Some(epoch)).await?;
    let mut conn = ctx.pool.acquire().await?;
    begin_immediate(&mut conn).await?;
    let outcome = async {
        open.session.ensure_open()?;
        let mut profile = latest_profile(&mut conn, &open.key).await?;
        if !profile.automatic {
            return Err(super::seal::invalid("This is not an automatic space"));
        }
        let previous = profile.clone();
        profile.space.query_string = SavedQuery::new(query)
            .encode()
            .map_err(|_| super::seal::invalid("Invalid protected search"))?;
        if let Some(state) = &mut profile.private_membership {
            state.meaning.clear();
        }
        let mut prepared = Prepared::empty();
        prepare_profile(
            &open.key,
            ctx.device,
            &previous,
            &mut profile,
            &mut prepared,
        )?;
        let ids = prepared.blob_ids()?;
        store(&mut conn, &prepared).await?;
        open.session.ensure_open()?;
        Ok((profile, ids))
    }
    .await;
    let (profile, ids) = settle(&mut conn, outcome).await?;
    *automatic = None;
    advance_profile(sessions, &open.session, &profile, ids)
}
