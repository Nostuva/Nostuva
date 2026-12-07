use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use tokio::sync::oneshot;
use webkit2gtk::{
    CookieManagerExt, CookiePersistentStorage, DownloadExt, WebContext, WebContextExt,
    WebsiteDataManager, WebsiteDataManagerExt, WebsiteDataManagerExtManual, WebsiteDataTypes,
};

use crate::links::browser::{
    sites::key_for_host, BrowserError, BrowserProfileKey, BrowserSiteScope, CookiePresence,
    NativeBrowserSite, NativeSiteTarget,
};

thread_local! {
    static STORES: RefCell<HashMap<PathBuf, Rc<NativeStore>>> = RefCell::new(HashMap::new());
}

pub(super) struct NativeStore {
    pub context: WebContext,
    manager: WebsiteDataManager,
    revision: Cell<u32>,
}

pub(super) fn kept(
    profiles: &Path,
    profile: &BrowserProfileKey,
) -> Result<Rc<NativeStore>, BrowserError> {
    let id = uuid::Uuid::parse_str(&profile.profile_id).map_err(|_| BrowserError::Stale)?;
    if id.is_nil() || id.to_string() != profile.profile_id {
        return Err(BrowserError::Stale);
    }
    let path = profiles.join(id.to_string());
    if let Some(store) = STORES.with(|stores| stores.borrow().get(&path).cloned()) {
        if profile.revision < store.revision.get() {
            return Err(BrowserError::Stale);
        }
        store.revision.set(profile.revision);
        return Ok(store);
    }
    let browser_root = profiles.parent().ok_or(BrowserError::NativeFailure)?;
    private_directory(browser_root)?;
    private_directory(profiles)?;
    private_directory(&path)?;
    let data = path.join("data");
    let cache = path.join("cache");
    private_directory(&data)?;
    private_directory(&cache)?;
    let cookies = path.join("cookies.sqlite");
    if std::fs::symlink_metadata(&cookies)
        .is_ok_and(|metadata| !metadata.is_file() || metadata.file_type().is_symlink())
    {
        return Err(BrowserError::NativeFailure);
    }
    let manager = WebsiteDataManager::builder()
        .base_data_directory(data.to_str().ok_or(BrowserError::NativeFailure)?)
        .base_cache_directory(cache.to_str().ok_or(BrowserError::NativeFailure)?)
        .build();
    if manager.is_ephemeral() {
        return Err(BrowserError::NativeFailure);
    }
    manager.set_persistent_credential_storage_enabled(false);
    let context = WebContext::with_website_data_manager(&manager);
    context.connect_download_started(|_, download| download.cancel());
    context
        .cookie_manager()
        .ok_or(BrowserError::NativeFailure)?
        .set_persistent_storage(
            cookies.to_str().ok_or(BrowserError::NativeFailure)?,
            CookiePersistentStorage::Sqlite,
        );
    let store = Rc::new(NativeStore {
        context,
        manager,
        revision: Cell::new(profile.revision),
    });
    STORES.with(|stores| stores.borrow_mut().insert(path, store.clone()));
    Ok(store)
}

fn private_directory(path: &Path) -> Result<(), BrowserError> {
    match std::fs::DirBuilder::new().mode(0o700).create(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            let metadata =
                std::fs::symlink_metadata(path).map_err(|_| BrowserError::NativeFailure)?;
            if metadata.is_dir()
                && !metadata.file_type().is_symlink()
                && metadata.permissions().mode() & 0o077 == 0
            {
                Ok(())
            } else {
                Err(BrowserError::NativeFailure)
            }
        }
        Err(_) => Err(BrowserError::NativeFailure),
    }
}

impl NativeStore {
    pub(super) async fn list_sites(&self) -> Result<Vec<NativeBrowserSite>, BrowserError> {
        let manager = self
            .context
            .cookie_manager()
            .ok_or(BrowserError::NativeFailure)?;
        #[allow(deprecated)]
        let hosts = manager
            .domains_with_cookies_future()
            .await
            .map_err(|_| BrowserError::NativeFailure)?;
        Ok(hosts
            .into_iter()
            .map(|host| NativeBrowserSite {
                host: host.to_string(),
                cookie_presence: CookiePresence::Present,
            })
            .collect())
    }

    pub(super) async fn delete_site(&self, target: NativeSiteTarget) -> Result<(), BrowserError> {
        let site = key_for_host(&target.site_key).map_err(|_| BrowserError::NativeFailure)?;
        if site.key != target.site_key || site.scope != target.scope {
            return Err(BrowserError::NativeFailure);
        }
        if target.scope == BrowserSiteScope::ExactHost {
            return Err(BrowserError::Unsupported);
        }
        let records = self
            .manager
            .fetch_future(WebsiteDataTypes::all())
            .await
            .map_err(|_| BrowserError::NativeFailure)?;
        let selected = records
            .iter()
            .filter(|record| {
                record.name().is_some_and(|host| {
                    key_for_host(&host)
                        .is_ok_and(|key| key.key == target.site_key && key.scope == target.scope)
                })
            })
            .collect::<Vec<_>>();
        if !selected.is_empty() {
            let (send, receive) = oneshot::channel();
            self.manager.remove(
                WebsiteDataTypes::all(),
                &selected,
                None::<&gtk::gio::Cancellable>,
                move |result| {
                    let _ = send.send(result.map_err(|_| BrowserError::NativeFailure));
                },
            );
            receive.await.map_err(|_| BrowserError::CleanupFailed)??;
        }
        let remaining = self
            .manager
            .fetch_future(WebsiteDataTypes::all())
            .await
            .map_err(|_| BrowserError::NativeFailure)?;
        let record_remains = remaining.iter().any(|record| {
            record.name().is_some_and(|host| {
                key_for_host(&host)
                    .is_ok_and(|key| key.key == target.site_key && key.scope == target.scope)
            })
        });
        let cookie_remains = self.list_sites().await?.iter().any(|site| {
            key_for_host(&site.host)
                .is_ok_and(|key| key.key == target.site_key && key.scope == target.scope)
        });
        if record_remains || cookie_remains {
            Err(BrowserError::NativeFailure)
        } else {
            Ok(())
        }
    }

    pub(super) async fn delete_all(&self) -> Result<(), BrowserError> {
        let (send, receive) = oneshot::channel();
        self.manager.clear(
            WebsiteDataTypes::all(),
            gtk::glib::TimeSpan::from_microseconds(0),
            None::<&gtk::gio::Cancellable>,
            move |result| {
                let _ = send.send(result.map_err(|_| BrowserError::NativeFailure));
            },
        );
        receive.await.map_err(|_| BrowserError::CleanupFailed)?
    }
}
