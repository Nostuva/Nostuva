mod access;
mod address;
mod dns;
mod error;
mod extract;
mod fetch;
mod host;
mod sites;
mod title;
mod work;

pub use access::{NetworkAccess, NetworkScope};
pub use dns::subscribe_dns_availability;
pub use error::PageError;
pub use extract::extract;
pub use fetch::{
    client, download, fetch, fetch_resource, media_client, saved_client, validate_url,
    DownloadOutcome, DownloadPace, Downloaded, PageClient, Resource,
};
pub use host::{normalize_host, site_key_for_host, SiteError, SiteIdentity, SiteKey, SiteScope};

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_HTML_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_TEXT_CHARS: usize = 100_000;
pub const MAX_IMAGE_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_ICON_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct PageDetails {
    pub url: String,
    pub title: Option<String>,
    pub original_title: Option<String>,
    pub description: Option<String>,
    pub main_image_url: Option<String>,
    pub icon_url: Option<String>,
    pub readable_text: String,
    pub site: Option<String>,
    pub fields: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FetchOutcome {
    Html(PageDetails),
    PlainLink(PlainLinkReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlainLinkReason {
    PrivateAddress,
    NonHtml,
    /// A media or binary response: the caller may download it and check its bytes.
    Media,
}
pub use address::{is_private_literal, is_public_address, resolve_public_url};
