use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::links::capture::{CaptureCancellation, CaptureOutput, CaptureRequest, CaptureTarget};

pub const BROWSER_DIRECTORY: &str = "link-browser";
pub const BROWSER_PROFILE_FILE: &str = "profile.json";
pub const BROWSER_SITES_FILE: &str = "sites.json";
pub const MAX_LOGIN_CHILDREN: usize = 2;
pub const BROWSER_TEARDOWN_SECONDS: u64 = 10;
pub const BROWSER_PAUSE_SECONDS: u64 = 15 * 60;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BrowserSessionKey {
    pub session_id: String,
}

pub use nostuva_page_details::{NetworkScope as BrowserNetworkScope, SiteScope as BrowserSiteScope};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BrowserProfileKey {
    pub profile_id: String,
    pub revision: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum BrowserStorage {
    Disposable,
    Kept { profile: BrowserProfileKey },
    MemoryOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserSiteInventory {
    Unavailable,
    CookieSites,
    KnownSites,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SavedLocalHttpSupport {
    Unavailable,
    Full,
    MacRestrictedHttp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserCapabilities {
    pub prepared_screenshots: bool,
    pub kept_profile: bool,
    pub memory_only: bool,
    pub site_inventory: BrowserSiteInventory,
    pub saved_local_http: SavedLocalHttpSupport,
}

pub struct BrowserSessionRequest {
    key: BrowserSessionKey,
    source: CaptureRequest,
    initial_url: String,
    network_access: nostuva_page_details::NetworkAccess,
    storage: BrowserStorage,
}

impl BrowserSessionRequest {
    pub fn new(
        key: BrowserSessionKey,
        source: CaptureRequest,
        upgrade_http: bool,
        network_scope: BrowserNetworkScope,
        profile: Option<BrowserProfileKey>,
        capabilities: BrowserCapabilities,
    ) -> Result<Self, BrowserError> {
        if !capabilities.prepared_screenshots {
            return Err(BrowserError::Unsupported);
        }
        let storage = match &source.target {
            CaptureTarget::Ordinary { .. } if capabilities.kept_profile => BrowserStorage::Kept {
                profile: profile.ok_or(BrowserError::Unsupported)?,
            },
            CaptureTarget::Protected { .. }
                if capabilities.memory_only && !cfg!(target_os = "android") =>
            {
                BrowserStorage::MemoryOnly
            }
            _ => return Err(BrowserError::Unsupported),
        };
        let (initial_url, _) = crate::links::capture::screenshot_url(&source.url, upgrade_http)
            .map_err(|_| BrowserError::NetworkDenied)?;
        let network_access =
            nostuva_page_details::NetworkAccess::for_native(&source.url, network_scope)
                .map_err(|_| BrowserError::NetworkDenied)?;
        Ok(Self {
            key,
            source,
            initial_url,
            network_access,
            storage,
        })
    }

    pub fn key(&self) -> &BrowserSessionKey {
        &self.key
    }

    pub fn source(&self) -> &CaptureRequest {
        &self.source
    }

    pub fn initial_url(&self) -> &str {
        &self.initial_url
    }

    pub fn network_scope(&self) -> BrowserNetworkScope {
        self.network_access.scope()
    }

    pub fn network_access(&self) -> &nostuva_page_details::NetworkAccess {
        &self.network_access
    }

    pub fn storage(&self) -> &BrowserStorage {
        &self.storage
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutomaticBrowserStorage {
    Disposable,
    Kept { profile: BrowserProfileKey },
}

pub struct AutomaticCapturePolicy {
    saved_url: String,
    network_access: nostuva_page_details::NetworkAccess,
    storage: AutomaticBrowserStorage,
}

impl AutomaticCapturePolicy {
    pub fn new(
        source: &CaptureRequest,
        network_scope: BrowserNetworkScope,
        enrolled_profile: Option<BrowserProfileKey>,
    ) -> Result<Self, String> {
        if !matches!(&source.target, CaptureTarget::Ordinary { .. }) {
            return Err("Automatic capture requires an ordinary link".into());
        }
        super::super::validation::page_url(&source.url)?;
        let network_access =
            nostuva_page_details::NetworkAccess::for_native(&source.url, network_scope)?;
        Ok(Self {
            saved_url: source.url.clone(),
            network_access,
            storage: match enrolled_profile {
                Some(profile) => AutomaticBrowserStorage::Kept { profile },
                None => AutomaticBrowserStorage::Disposable,
            },
        })
    }

    pub fn saved_url(&self) -> &str {
        &self.saved_url
    }

    pub fn network_scope(&self) -> BrowserNetworkScope {
        self.network_access.scope()
    }

    pub fn network_access(&self) -> &nostuva_page_details::NetworkAccess {
        &self.network_access
    }

    pub fn storage(&self) -> &AutomaticBrowserStorage {
        &self.storage
    }

    pub fn require_public_disposable(&self) -> Result<(), String> {
        if self.network_scope() == BrowserNetworkScope::PublicOnly
            && self.storage == AutomaticBrowserStorage::Disposable
        {
            Ok(())
        } else {
            Err("Capture routing is not supported by this adapter".into())
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserPageState {
    pub key: BrowserSessionKey,
    pub viewed_url: String,
    pub document_generation: u32,
    pub can_go_back: bool,
    pub loading: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserSessionPhase {
    Preparing,
    Capturing,
    Paused,
    Closing,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserSessionStatus {
    pub page: BrowserPageState,
    pub phase: BrowserSessionPhase,
    pub pause_remaining_seconds: Option<u32>,
}

pub enum BrowserAction {
    PageChanged(BrowserPageState),
    CaptureRequested(BrowserPageState),
    CloseRequested(BrowserSessionKey),
    AvailabilityUnresolved {
        key: BrowserSessionKey,
    },
    AvailabilityChanged {
        key: BrowserSessionKey,
        foreground: bool,
    },
    Failed {
        key: BrowserSessionKey,
        error: BrowserError,
    },
    EnrollmentRequested {
        key: BrowserSessionKey,
        enabled: bool,
    },
}

pub trait BrowserObserver: Send + Sync {
    fn observe(&self, action: BrowserAction);
}

pub struct BrowserPairRequest {
    pub key: BrowserSessionKey,
    pub document_generation: u32,
}

pub struct BrowserPairOutput {
    pub key: BrowserSessionKey,
    pub viewed_url: String,
    pub document_generation: u32,
    pub elapsed_ms: u64,
    pub output: CaptureOutput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserError {
    Cancelled,
    Stale,
    Busy,
    Unsupported,
    NetworkDenied,
    InsecurePage,
    CleanupFailed,
    NativeFailure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CookiePresence {
    Present,
    Absent,
    Unknown,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserSiteSummary {
    pub site_key: String,
    pub scope: BrowserSiteScope,
    pub enrolled_for_automatic: bool,
    pub cookie_presence: CookiePresence,
    pub clearing: bool,
    pub can_delete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserProfileState {
    Active,
    Clearing,
    Quarantined,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserSiteData {
    pub profile: Option<BrowserProfileKey>,
    pub profile_state: BrowserProfileState,
    pub inventory: BrowserSiteInventory,
    pub inventory_incomplete: bool,
    pub clearing_all: bool,
    pub requires_restart: bool,
    pub can_delete_all: bool,
    pub sites: Vec<BrowserSiteSummary>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NativeSiteTarget {
    pub site_key: String,
    pub scope: BrowserSiteScope,
    pub origins: Vec<String>,
}

pub struct NativeBrowserSite {
    pub host: String,
    pub cookie_presence: CookiePresence,
}

#[async_trait::async_trait]
pub trait BrowserAdapter: Send + Sync {
    fn capabilities(&self) -> BrowserCapabilities;

    fn supports_site_erase(&self, _scope: BrowserSiteScope) -> bool {
        false
    }

    async fn begin(
        &self,
        app: tauri::AppHandle,
        request: BrowserSessionRequest,
        cancellation: CaptureCancellation,
        observer: Arc<dyn BrowserObserver>,
    ) -> Result<(), BrowserError>;

    async fn capture_pair(
        &self,
        app: tauri::AppHandle,
        request: BrowserPairRequest,
        cancellation: CaptureCancellation,
    ) -> Result<BrowserPairOutput, BrowserError>;

    async fn close(
        &self,
        app: tauri::AppHandle,
        key: BrowserSessionKey,
    ) -> Result<(), BrowserError>;

    async fn pause(
        &self,
        app: tauri::AppHandle,
        key: BrowserSessionKey,
    ) -> Result<(), BrowserError>;

    async fn resume(
        &self,
        app: tauri::AppHandle,
        key: BrowserSessionKey,
    ) -> Result<BrowserPageState, BrowserError>;

    async fn list_sites(
        &self,
        app: tauri::AppHandle,
        profile: BrowserProfileKey,
    ) -> Result<Vec<NativeBrowserSite>, BrowserError>;

    async fn delete_site(
        &self,
        app: tauri::AppHandle,
        profile: BrowserProfileKey,
        target: NativeSiteTarget,
    ) -> Result<(), BrowserError>;

    async fn delete_all(
        &self,
        app: tauri::AppHandle,
        profile: BrowserProfileKey,
    ) -> Result<(), BrowserError>;
}
