use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{FutureExt, StreamExt};
use zbus::message::Type;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{Connection, MatchRule, Message, MessageStream, Proxy};

use super::state::{NativeGate, ReadTicket, Reading};

const SERVICE: &str = "org.freedesktop.login1";
const MANAGER_PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.freedesktop.login1.Session";
const USER: &str = "org.freedesktop.login1.User";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

struct Binding {
    id: String,
    path: OwnedObjectPath,
    #[cfg(all(test, feature = "link-capture-native-tests"))]
    method: &'static str,
}

struct Snapshot {
    reading: Reading,
    sleeping: bool,
}

struct PendingRead {
    ticket: ReadTicket,
    result: Pin<Box<dyn Future<Output = zbus::Result<Snapshot>> + Send>>,
}

fn unavailable() -> zbus::Error {
    zbus::Error::Failure("Linux application availability is unavailable".into())
}

async fn proxy<'a>(
    connection: &Connection,
    path: &'a str,
    interface: &'a str,
) -> zbus::Result<Proxy<'a>> {
    Proxy::new(connection, SERVICE, path, interface).await
}

async fn validate(
    connection: &Connection,
    path: OwnedObjectPath,
    expected_id: Option<&str>,
    uid: u32,
    _method: &'static str,
) -> zbus::Result<Binding> {
    if path.as_str() == "/" {
        return Err(unavailable());
    }
    let session = proxy(connection, path.as_str(), SESSION).await?;
    let (owner, _): (u32, OwnedObjectPath) = session.get_property("User").await?;
    let kind: String = session.get_property("Type").await?;
    let id: String = session.get_property("Id").await?;
    if owner != uid
        || !matches!(kind.as_str(), "x11" | "wayland")
        || id.is_empty()
        || expected_id.is_some_and(|expected| expected != id)
    {
        return Err(unavailable());
    }
    Ok(Binding {
        id,
        path: path.clone(),
        #[cfg(all(test, feature = "link-capture-native-tests"))]
        method: _method,
    })
}

async fn bind(connection: &Connection, pid: u32, uid: u32) -> zbus::Result<Binding> {
    let manager = proxy(connection, MANAGER_PATH, MANAGER).await?;
    match manager
        .call::<_, _, OwnedObjectPath>("GetSessionByPID", &(pid,))
        .await
    {
        Ok(path) => validate(connection, path, None, uid, "bound-process-session").await,
        Err(zbus::Error::MethodError(name, _, _))
            if name.as_str() == "org.freedesktop.login1.NoSessionForPID" =>
        {
            let user_path: OwnedObjectPath = manager.call("GetUserByPID", &(pid,)).await?;
            let user = proxy(connection, user_path.as_str(), USER).await?;
            let (id, path): (String, OwnedObjectPath) = user.get_property("Display").await?;
            if id.is_empty() || path.as_str() == "/" {
                return Err(unavailable());
            }
            validate(connection, path, Some(&id), uid, "bound-user-display").await
        }
        Err(error) => Err(error),
    }
}

fn boolean(fields: &HashMap<String, OwnedValue>, name: &str) -> zbus::Result<bool> {
    fields
        .get(name)
        .and_then(|value| bool::try_from(value).ok())
        .ok_or_else(unavailable)
}

async fn snapshot(connection: &Connection, path: &str) -> zbus::Result<Snapshot> {
    let properties = proxy(connection, path, PROPERTIES).await?;
    let fields: HashMap<String, OwnedValue> = properties.call("GetAll", &(SESSION,)).await?;
    let manager = proxy(connection, MANAGER_PATH, MANAGER).await?;
    Ok(Snapshot {
        reading: Reading {
            active: boolean(&fields, "Active")?,
            locked: boolean(&fields, "LockedHint")?,
        },
        sleeping: manager.get_property("PreparingForSleep").await?,
    })
}

fn request_read(connection: &Connection, binding: &Binding, gate: &NativeGate) -> PendingRead {
    let connection = connection.clone();
    let path = binding.path.clone();
    PendingRead {
        ticket: gate.ticket(),
        result: Box::pin(async move {
            tokio::time::timeout(Duration::from_secs(3), snapshot(&connection, path.as_str()))
                .await
                .map_err(|_| unavailable())?
        }),
    }
}

fn session_signal(message: &Message, binding: &Binding, gate: &NativeGate) -> zbus::Result<bool> {
    let header = message.header();
    let path = header.path().map(|value| value.as_str());
    let interface = header.interface().map(|value| value.as_str());
    let member = header.member().map(|value| value.as_str());
    if path == Some(MANAGER_PATH) && interface == Some(MANAGER) {
        match member {
            Some("SessionRemoved") => {
                let (id, path): (String, OwnedObjectPath) = message.body().deserialize()?;
                if id == binding.id || path == binding.path {
                    return Err(unavailable());
                }
            }
            Some("PrepareForSleep") => {
                let (sleeping,): (bool,) = message.body().deserialize()?;
                gate.sleep(sleeping);
                return Ok(true);
            }
            _ => {}
        }
        return Ok(false);
    }
    if path != Some(binding.path.as_str()) {
        return Ok(false);
    }
    match (interface, member) {
        (Some(SESSION), Some("Lock")) => {
            gate.lock_requested();
            Ok(true)
        }
        (Some(SESSION), Some("Unlock")) => Ok(true),
        (Some(PROPERTIES), Some("PropertiesChanged")) => {
            let (interface, changed, invalidated): (
                String,
                HashMap<String, OwnedValue>,
                Vec<String>,
            ) = message.body().deserialize()?;
            if interface != SESSION {
                return Ok(false);
            }
            if invalidated
                .iter()
                .any(|name| matches!(name.as_str(), "Active" | "LockedHint"))
            {
                gate.invalidated();
                return Ok(true);
            }
            let active = changed
                .get("Active")
                .map(|_| boolean(&changed, "Active"))
                .transpose()?;
            let locked = changed
                .get("LockedHint")
                .map(|_| boolean(&changed, "LockedHint"))
                .transpose()?;
            if active.is_some() || locked.is_some() {
                gate.changed_values(active, locked);
                return Ok(true);
            }
            Ok(false)
        }
        _ => Ok(false),
    }
}

fn retain_discovery(
    messages: &mut VecDeque<Message>,
    message: Message,
    gate: &NativeGate,
) -> zbus::Result<()> {
    if messages.len() >= 128 {
        gate.invalidated();
        #[cfg(all(test, feature = "link-capture-native-tests"))]
        gate.record("binding-buffer-pressure", None, None);
        return Err(unavailable());
    }
    messages.push_back(message);
    Ok(())
}

fn first_copy(message: &Message, order: &mut VecDeque<u32>, seen: &mut HashSet<u32>) -> bool {
    let serial = message.primary_header().serial_num().get();
    if !seen.insert(serial) {
        return false;
    }
    order.push_back(serial);
    if order.len() > 256 {
        seen.remove(&order.pop_front().unwrap());
    }
    true
}

async fn watch_connection(connection: Connection, gate: Arc<NativeGate>) -> zbus::Result<()> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    let dbus = tokio::time::timeout_at(deadline, zbus::fdo::DBusProxy::new(&connection))
        .await
        .map_err(|_| unavailable())??;
    let mut owner_changes = tokio::time::timeout_at(
        deadline,
        dbus.receive_name_owner_changed_with_args(&[(0, SERVICE)]),
    )
    .await
    .map_err(|_| unavailable())??;
    let manager_rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SERVICE)?
        .path(MANAGER_PATH)?
        .build();
    let mut manager_signals = tokio::time::timeout_at(
        deadline,
        MessageStream::for_match_rule(manager_rule, &connection, Some(128)),
    )
    .await
    .map_err(|_| unavailable())??;
    let discovery_rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(SERVICE)?
        .path_namespace("/org/freedesktop/login1/session")?
        .build();
    let mut discovery_signals = tokio::time::timeout_at(
        deadline,
        MessageStream::for_match_rule(discovery_rule, &connection, Some(128)),
    )
    .await
    .map_err(|_| unavailable())??;
    let discovery = async {
        let binding = bind(&connection, std::process::id(), unsafe { libc::getuid() }).await?;
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(SERVICE)?
            .path(binding.path.clone())?
            .build();
        let sessions = MessageStream::for_match_rule(rule, &connection, Some(128)).await?;
        Ok::<_, zbus::Error>((binding, sessions))
    };
    tokio::pin!(discovery);
    let mut prefetched = VecDeque::new();
    let (binding, session_signals) = loop {
        tokio::select! {
            biased;
            _ = tokio::time::sleep_until(deadline) => return Err(unavailable()),
            changed = owner_changes.next() => {
                let _ = changed.ok_or_else(unavailable)?;
                return Err(unavailable());
            }
            message = manager_signals.next() => {
                retain_discovery(&mut prefetched, message.ok_or_else(unavailable)??, &gate)?;
            }
            message = discovery_signals.next() => {
                retain_discovery(&mut prefetched, message.ok_or_else(unavailable)??, &gate)?;
            }
            result = &mut discovery => break result?,
        }
    };
    loop {
        match discovery_signals.next().now_or_never() {
            Some(Some(message)) => retain_discovery(&mut prefetched, message?, &gate)?,
            Some(None) => return Err(unavailable()),
            None => break,
        }
    }
    drop(discovery_signals);
    gate.binding_started();
    #[cfg(all(test, feature = "link-capture-native-tests"))]
    gate.record(binding.method, None, None);
    let mut seen = HashSet::new();
    let mut order = VecDeque::new();
    for message in prefetched {
        if first_copy(&message, &mut order, &mut seen) {
            session_signal(&message, &binding, &gate)?;
        }
    }
    let mut signals = futures_util::stream::select(manager_signals, session_signals);
    let mut refreshes = gate.refreshes();
    let mut pending = Some(request_read(&connection, &binding, &gate));
    let mut read_again = false;
    loop {
        tokio::select! {
            biased;
            changed = owner_changes.next() => {
                let _ = changed.ok_or_else(unavailable)?;
                return Err(unavailable());
            }
            message = signals.next() => {
                let message = message.ok_or_else(unavailable)??;
                if first_copy(&message, &mut order, &mut seen) {
                    read_again |= session_signal(&message, &binding, &gate)?;
                }
            }
            changed = refreshes.changed() => {
                changed.map_err(|_| unavailable())?;
                read_again = true;
            }
            result = async { pending.as_mut().unwrap().result.as_mut().await }, if pending.is_some() => {
                let ticket = pending.take().unwrap().ticket;
                let result = result?;
                read_again |= !gate.reading_with_sleep(ticket, result.reading, result.sleeping);
            }
        }
        if pending.is_none() && read_again {
            read_again = false;
            pending = Some(request_read(&connection, &binding, &gate));
        }
    }
}

pub(super) async fn watch(gate: Arc<NativeGate>) {
    loop {
        let result = async {
            let connection = Connection::system().await?;
            watch_connection(connection, gate.clone()).await
        }
        .await;
        gate.unavailable();
        if result.is_err() {
            log::debug!("Linux browser application availability authority is unavailable");
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}
