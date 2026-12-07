export interface BrowserSessionKey {
  sessionId: string;
}

export type BrowserNetworkScope = "public_only" | "saved_local";
export type BrowserSiteInventory =
  "unavailable" | "cookie_sites" | "known_sites";
export type SavedLocalHttpSupport =
  "unavailable" | "full" | "mac_restricted_http";

export interface BrowserCapabilities {
  preparedScreenshots: boolean;
  keptProfile: boolean;
  memoryOnly: boolean;
  siteInventory: BrowserSiteInventory;
  savedLocalHttp: SavedLocalHttpSupport;
}

export interface BrowserPageState {
  key: BrowserSessionKey;
  viewedUrl: string;
  documentGeneration: number;
  canGoBack: boolean;
  loading: boolean;
}

export type BrowserSessionPhase =
  "preparing" | "capturing" | "paused" | "closing";

export interface BrowserSessionStatus {
  page: BrowserPageState;
  phase: BrowserSessionPhase;
  pauseRemainingSeconds: number | null;
}

export type BrowserError =
  | "cancelled"
  | "stale"
  | "busy"
  | "unsupported"
  | "network_denied"
  | "insecure_page"
  | "cleanup_failed"
  | "native_failure";

export type CookiePresence = "present" | "absent" | "unknown";
export type BrowserSiteScope = "registrable_site" | "exact_host";

export interface BrowserSiteSummary {
  siteKey: string;
  scope: BrowserSiteScope;
  enrolledForAutomatic: boolean;
  cookiePresence: CookiePresence;
  clearing: boolean;
  canDelete: boolean;
}

export interface BrowserSiteData {
  profile: { profileId: string; revision: number } | null;
  profileState: "active" | "clearing" | "quarantined";
  inventory: BrowserSiteInventory;
  inventoryIncomplete: boolean;
  clearingAll: boolean;
  requiresRestart: boolean;
  canDeleteAll: boolean;
  sites: BrowserSiteSummary[];
}
