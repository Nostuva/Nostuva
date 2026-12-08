//! "Add a device": the invitation on a device already in the account, and joining with its
//! code on a new device. The protocol is `sync::pairing`.

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iroh::EndpointId;
use serde::Serialize;
use sqlx::SqlitePool;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::oneshot;

use crate::commands::sync::{start_sync, within_secret_store_timeout};
use crate::identity::{self, keys, AccountKeys};
use crate::structs::sync::DeviceIdentityResponse;
use crate::sync::devices;
use crate::sync::keystore;
use crate::sync::pairing::{self, code::PairingCode, InviterHost, JoinRequest, Refusal, Welcome};
use crate::sync::state::SyncManagedState;
use crate::sync::transport::config::{RelayConfig, TransportConfig};
use crate::sync::transport::endpoint_key::load_or_create_endpoint_key;
use crate::sync::transport::iroh_transport::bind_pairing_endpoint;
use crate::sync::transport::persisted;
use crate::{db, secrets};

pub const NEEDS_PHRASE: &str = "needs_phrase";
const TRANSPORT_WAIT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingInvite {
    pub code: String,
    pub qr_svg: String,
    pub expires_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PairingRequestEvent {
    device_name: String,
    platform: String,
    check: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PairingCheckEvent {
    check: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PairingFinishedEvent {
    device_name: String,
    added: bool,
    reason: Option<String>,
}

/// The approval waiting on the person, with the invitation it belongs to.
static PENDING_APPROVAL: Mutex<Option<([u8; 16], oneshot::Sender<bool>)>> = Mutex::new(None);

fn take_pending(invite_id: Option<&[u8; 16]>) -> Option<oneshot::Sender<bool>> {
    let mut pending = PENDING_APPROVAL.lock().unwrap_or_else(|p| p.into_inner());
    if invite_id.is_some_and(|id| pending.as_ref().is_some_and(|(open, _)| open != id)) {
        return None;
    }
    pending.take().map(|(_, answer)| answer)
}

struct AppInviter {
    app: AppHandle,
}

#[async_trait::async_trait]
impl InviterHost for AppInviter {
    async fn approve(&self, request: &JoinRequest, check: &str) -> bool {
        let (answer, answered) = oneshot::channel();
        *PENDING_APPROVAL.lock().unwrap_or_else(|p| p.into_inner()) =
            Some((request.invite_id, answer));
        let _ = self.app.emit(
            "pairing:request",
            PairingRequestEvent {
                device_name: devices::clean_name(&request.device_name),
                platform: devices::clean_platform(&request.platform),
                check: check.to_string(),
            },
        );
        answered.await.unwrap_or(false)
    }

    async fn welcome(
        &self,
        joiner: EndpointId,
        seen_at: Vec<SocketAddr>,
        request: &JoinRequest,
    ) -> Result<Welcome, String> {
        let pool = db::get_pool(&self.app)?;
        let store = secrets::app_store(&self.app)?;
        let welcome = welcome_for(&pool, store.as_ref(), request).await?;
        persisted::remember_known_peer(&pool, joiner).await?;
        persisted::remember_peer_addresses(&pool, joiner, &seen_at).await?;
        if let Some(engine) = self
            .app
            .state::<SyncManagedState>()
            .engine
            .lock()
            .await
            .as_ref()
        {
            engine.pin_peer(joiner, seen_at);
        }
        Ok(welcome)
    }

    async fn not_sent(&self, welcome: &Welcome) {
        let Ok(pool) = db::get_pool(&self.app) else {
            return;
        };
        if let Err(error) = sqlx::query("DELETE FROM account_devices WHERE device_index = $1")
            .bind(i64::from(welcome.device_index))
            .execute(&pool)
            .await
        {
            log::warn!("Couldn't unlist a device that never received the account: {error}");
        }
    }

    fn finished(&self, request: &JoinRequest, outcome: Result<(), Refusal>) {
        take_pending(Some(&request.invite_id));
        let _ = self.app.emit(
            "pairing:finished",
            PairingFinishedEvent {
                device_name: devices::clean_name(&request.device_name),
                added: outcome.is_ok(),
                reason: outcome.err().map(|refusal| refusal.to_string()),
            },
        );
        let _ = self.app.emit("sync:devices", ());
    }
}

/// Registers the new device and gathers what it needs. The device key is derived from the
/// account key and the index chosen here, so this device lists it before it ever connects.
pub async fn welcome_for(
    pool: &SqlitePool,
    store: &dyn secrets::SecretStore,
    request: &JoinRequest,
) -> Result<Welcome, String> {
    let master = keystore::load_master_signing_key(pool, store)
        .await?
        .ok_or("This device doesn't hold the account key.")?;
    let sync_enc_key = keystore::load_sync_enc_key(pool, store).await?;
    let (x25519_pub, own_name, own_platform): (Vec<u8>, String, String) = sqlx::query_as(
        "SELECT x25519_pub, device_name, device_platform FROM device_identity WHERE id = 1",
    )
    .fetch_one(pool)
    .await
    .map_err(|e| e.to_string())?;
    let device_index = identity::fresh_device_index(pool).await?;
    let (_, device_pub) = keys::derive_paired_device_keypair(&master, device_index);
    sqlx::query(
        "INSERT INTO account_devices (device_index, device_name, device_platform, device_pub, device_cert)
         VALUES ($1, $2, $3, $4, x'')",
    )
    .bind(i64::from(device_index))
    .bind(devices::clean_name(&request.device_name))
    .bind(devices::clean_platform(&request.platform))
    .bind(&device_pub.to_bytes()[..])
    .execute(pool)
    .await
    .map_err(|e| format!("Couldn't list the new device: {e}"))?;
    crate::sync::snapshots::inviting(pool).await?;
    let relay_url = match persisted::load_stored_config(pool)
        .await
        .unwrap_or_default()
        .relay
    {
        RelayConfig::Custom { urls } => urls.into_iter().next(),
        RelayConfig::Disabled => None,
    };
    Ok(Welcome {
        master_secret: master.to_bytes(),
        master_pub: master.verifying_key().to_bytes(),
        x25519_pub: x25519_pub
            .try_into()
            .map_err(|_| "The stored account key is damaged.".to_string())?,
        sync_enc_key,
        device_index,
        inviter_name: own_name,
        inviter_platform: own_platform,
        relay_url,
    })
}

#[tauri::command]
pub async fn has_account_key(app: AppHandle) -> Result<bool, String> {
    let pool = db::get_pool(&app)?;
    let store = secrets::app_store(&app)?;
    within_secret_store_timeout(async move {
        keystore::load_master_signing_key(&pool, store.as_ref())
            .await
            .map(|key| key.is_some())
    })
    .await
    .ok_or("The system keyring didn't answer in time. Unlock it and try again.")?
}

#[tauri::command]
pub async fn unlock_account_key(app: AppHandle, seed_phrase: String) -> Result<(), String> {
    let pool = db::get_pool(&app)?;
    let store = secrets::app_store(&app)?;
    within_secret_store_timeout(async move {
        identity::recovery::unlock_account_key(&pool, store.as_ref(), &seed_phrase)
            .await
            .map_err(String::from)
    })
    .await
    .ok_or("The system keyring didn't answer in time. Unlock it and try again.")?
}

fn shareable(address: &SocketAddr) -> bool {
    match address.ip() {
        IpAddr::V4(ip) => !(ip.is_loopback() || ip.is_unspecified() || ip.is_link_local()),
        IpAddr::V6(ip) => {
            !(ip.is_loopback() || ip.is_unspecified() || (ip.segments()[0] & 0xffc0) == 0xfe80)
        }
    }
}

async fn running_address(app: &AppHandle) -> Result<iroh::EndpointAddr, String> {
    let deadline = Instant::now() + TRANSPORT_WAIT;
    loop {
        if let Some(engine) = app.state::<SyncManagedState>().engine.lock().await.as_ref() {
            if let Some(address) = engine.transport_address() {
                return Ok(address);
            }
        }
        if Instant::now() >= deadline {
            return Err(
                "Sync couldn't start its connection. Check the network and try again.".to_string(),
            );
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

fn qr_svg(text: &str) -> Result<String, String> {
    let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M)
        .map_err(|e| e.to_string())?;
    Ok(code
        .render::<qrcode::render::svg::Color>()
        .min_dimensions(240, 240)
        .quiet_zone(true)
        .dark_color(qrcode::render::svg::Color("#000000"))
        .light_color(qrcode::render::svg::Color("#ffffff"))
        .build())
}

/// Opens a 5-minute invitation on this device. Turns sync on: the new device dials it.
#[tauri::command]
pub async fn create_pairing_invite(app: AppHandle) -> Result<PairingInvite, String> {
    if !has_account_key(app.clone()).await? {
        return Err(NEEDS_PHRASE.to_string());
    }
    start_sync(app.clone()).await?;
    let address = running_address(&app).await?;
    let pool = db::get_pool(&app)?;
    let relay_url = match persisted::load_stored_config(&pool)
        .await
        .unwrap_or_default()
        .relay
    {
        RelayConfig::Custom { urls } => urls.into_iter().next(),
        RelayConfig::Disabled => None,
    };
    let invite = pairing::INVITES.open(Arc::new(AppInviter { app: app.clone() }), Instant::now());
    let code = PairingCode {
        endpoint_id: address.id,
        relay_url,
        addrs: address.ip_addrs().copied().filter(shareable).collect(),
        invite_id: invite.id,
        secret: *invite.secret,
    }
    .encode();
    let left = invite.expires_at.saturating_duration_since(Instant::now());
    Ok(PairingInvite {
        qr_svg: qr_svg(&code)?,
        code,
        expires_at: crate::sync::snapshots::now_millis() + left.as_millis() as i64,
    })
}

#[tauri::command]
pub fn cancel_pairing_invite() {
    pairing::INVITES.close(None);
    if let Some(answer) = take_pending(None) {
        let _ = answer.send(false);
    }
}

#[tauri::command]
pub fn answer_pairing_request(approve: bool) -> Result<(), String> {
    let answer = take_pending(None).ok_or("That request is no longer waiting.")?;
    answer
        .send(approve)
        .map_err(|_| "That request is no longer waiting.".to_string())
}

/// Joins the account of the device that shows `code`. Waits until that device approves.
#[tauri::command]
pub async fn join_with_pairing_code(
    app: AppHandle,
    code: String,
    device_name: String,
) -> Result<DeviceIdentityResponse, String> {
    if identity::has_identity(&app).await? {
        return Err("This device is already set up for sync.".to_string());
    }
    let code = PairingCode::decode(&code).map_err(|e| e.to_string())?;
    let pool = db::get_pool(&app)?;
    let store = secrets::app_store(&app)?;
    let key_store = secrets::app_store(&app)?;
    let endpoint_key = within_secret_store_timeout(async move {
        load_or_create_endpoint_key(key_store.as_ref()).map_err(|e| e.to_string())
    })
    .await
    .ok_or("The system keyring didn't answer in time. Unlock it and try again.")??;
    let port = match persisted::load_listen_port(&pool).await {
        Some(port) => port,
        None => {
            let port = rand::random_range(20_000..60_000);
            persisted::save_listen_port(&pool, port).await?;
            port
        }
    };
    let config = TransportConfig {
        relay: code.relay(),
    };
    let endpoint = bind_pairing_endpoint(&config, endpoint_key, Some(port))
        .await
        .map_err(|e| e.to_string())?;
    let joined = pairing::join(
        &endpoint,
        &code,
        &device_name,
        &identity::get_platform(),
        |check| {
            let _ = app.emit(
                "pairing:check",
                PairingCheckEvent {
                    check: check.to_string(),
                },
            );
        },
    )
    .await;
    let joined = match joined {
        Ok(joined) => joined,
        Err(error) => {
            endpoint.close().await;
            return Err(error.into());
        }
    };
    let created = adopt_welcome(&pool, store.as_ref(), &code, &joined.welcome, &device_name).await;
    let created = match created {
        Ok(created) => crate::sync::snapshots::expect_duplicate_review(&pool)
            .await
            .map(|()| created),
        Err(error) => Err(error),
    };
    if created.is_ok() {
        joined.confirm().await;
    }
    endpoint.close().await;
    let created = created?;
    start_sync(app.clone()).await?;
    Ok(created)
}

/// Stores the account on this device and remembers the inviting device and its relay.
pub async fn adopt_welcome(
    pool: &SqlitePool,
    store: &dyn secrets::SecretStore,
    code: &PairingCode,
    welcome: &Welcome,
    device_name: &str,
) -> Result<DeviceIdentityResponse, String> {
    let account = AccountKeys {
        master: ed25519_dalek::SigningKey::from_bytes(&welcome.master_secret),
        x25519_pub: welcome.x25519_pub,
        sync_enc_key: welcome.sync_enc_key,
    };
    let created =
        identity::create_paired_identity(pool, store, &account, welcome.device_index, device_name)
            .await?;
    if persisted::load_stored_config(pool).await.is_none() {
        if let Some(url) = welcome.relay_url.as_deref().or(code.relay_url.as_deref()) {
            let relay = RelayConfig::single(url);
            if relay.relay_urls().is_ok() {
                persisted::save_config(pool, &TransportConfig { relay }).await?;
            }
        }
    }
    persisted::remember_known_peer(pool, code.endpoint_id).await?;
    persisted::remember_peer_addresses(pool, code.endpoint_id, &code.addrs).await?;
    devices::remember_inviter(
        pool,
        &code.endpoint_id.to_string(),
        &welcome.inviter_name,
        &welcome.inviter_platform,
    )
    .await?;
    Ok(created)
}
