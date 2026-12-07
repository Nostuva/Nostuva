//! Display-sized copies of stored images, so cards and the image page never decode a 12 to 200
//! megapixel original unless the user zooms. They are a local cache: never synced, backed up or
//! written for protected media; any of them can be deleted and is rebuilt.

mod build;
mod worker;

use crate::media::display;
use crate::storage_paths::{derived_marker_relpath, derived_relpath};
use std::fs;
use std::path::{Path, PathBuf};

pub use build::discard;
pub use worker::{ask, enqueue, is_plain, long_edge, note_activity, start, Job};

/// Long edges built after import and in the background.
pub const EDGES: [u32; 4] = [400, 800, 1600, 3200];
/// Built only when a window asks for more than the 3200 copy (a 4K or 5K display).
pub const LARGE_EDGE: u32 = 5120;
/// A copy is made only when the original is this much longer than it.
const MARGIN: f64 = 1.1;
const MAX_WANTED_PIXELS: u32 = 16_384;

pub fn may_derive(mime_type: &str) -> bool {
    match mime_type {
        "image/jpeg" | "image/png" | "image/webp" | "image/bmp" | "image/tiff" => true,
        "image/heic" | "image/heif" | "image/avif" => display::needs_display_copy(mime_type),
        _ => false,
    }
}

pub fn edges_below(long_edge: u32, edges: &[u32]) -> Vec<u32> {
    edges
        .iter()
        .copied()
        .filter(|edge| f64::from(long_edge) > f64::from(*edge) * MARGIN)
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// The picture fills the box and is cropped (cards): both sides must be covered.
    Cover,
    /// The picture fits inside the box (the image page): one side reaching the box is enough.
    Contain,
}

/// The device-pixel box a surface will draw the picture into, from `?fit=cover&w=..&h=..`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Want {
    pub fit: Fit,
    pub width: u32,
    pub height: u32,
}

impl Want {
    pub fn from_query(query: &str) -> Option<Self> {
        let mut fit = None;
        let mut width = 0;
        let mut height = 0;
        for pair in query.split('&') {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            match key {
                "fit" => {
                    fit = match value {
                        "cover" => Some(Fit::Cover),
                        "contain" => Some(Fit::Contain),
                        _ => None,
                    }
                }
                "w" => width = value.parse::<u32>().ok()?.min(MAX_WANTED_PIXELS),
                "h" => height = value.parse::<u32>().ok()?.min(MAX_WANTED_PIXELS),
                _ => {}
            }
        }
        let fit = fit?;
        (width > 0 || height > 0).then_some(Self { fit, width, height })
    }

    pub fn met_by(&self, width: u32, height: u32) -> bool {
        match self.fit {
            Fit::Cover => width >= self.width && height >= self.height,
            Fit::Contain => {
                (self.width > 0 && width >= self.width)
                    || (self.height > 0 && height >= self.height)
            }
        }
    }
}

/// A stored plain image a copy can be made from.
#[derive(Clone, Debug)]
pub struct Source {
    pub root: PathBuf,
    pub hash: String,
    pub mime_type: String,
    pub original: PathBuf,
    /// `attachments.width`/`height` long edge; orientation does not change it.
    pub long_edge: Option<u32>,
}

impl Source {
    pub fn expected_edges(&self) -> Option<Vec<u32>> {
        self.long_edge.map(|long| edges_below(long, &EDGES))
    }

    /// True once the standard copies were built, or the image turned out to have none.
    pub fn is_settled(&self) -> bool {
        self.root.join(derived_marker_relpath(&self.hash)).exists()
    }

    pub fn manifest(&self) -> Option<Manifest> {
        Manifest::read(&self.root, &self.hash)
    }

    pub fn job(&self) -> Job {
        Job {
            hash: self.hash.clone(),
            mime_type: self.mime_type.clone(),
            long_edge: self.long_edge,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Derived {
    pub edge: u32,
    pub width: u32,
    pub height: u32,
    pub extension: String,
}

impl Derived {
    pub fn path(&self, root: &Path, hash: &str) -> PathBuf {
        root.join(derived_relpath(hash, self.edge, &self.extension))
    }
}

/// `<hash>_done`: the decoded long edge (`0` for a picture that gets no copies), then one line
/// per copy: `<edge> <width> <height> <extension>`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    pub long_edge: u32,
    pub copies: Vec<Derived>,
}

impl Manifest {
    pub fn read(root: &Path, hash: &str) -> Option<Self> {
        let text = fs::read_to_string(root.join(derived_marker_relpath(hash))).ok()?;
        let mut lines = text.lines();
        let long_edge = lines.next()?.trim().parse().ok()?;
        let mut copies: Vec<Derived> = lines
            .filter_map(|line| {
                let mut parts = line.split_whitespace();
                Some(Derived {
                    edge: parts.next()?.parse().ok()?,
                    width: parts.next()?.parse().ok()?,
                    height: parts.next()?.parse().ok()?,
                    extension: parts
                        .next()
                        .filter(|ext| matches!(*ext, "jpg" | "webp"))?
                        .to_string(),
                })
            })
            .collect();
        copies.sort_by_key(|copy| copy.edge);
        Some(Self { long_edge, copies })
    }

    pub fn render(&self) -> String {
        let mut text = format!("{}\n", self.long_edge);
        for copy in &self.copies {
            text.push_str(&format!(
                "{} {} {} {}\n",
                copy.edge, copy.width, copy.height, copy.extension
            ));
        }
        text
    }
}

/// Every local cache file made from the content `hash`: the display copy and the derived
/// copies. Removing them never loses data.
pub fn cache_relpaths(hash: &str) -> Vec<String> {
    let mut paths = vec![
        crate::storage_paths::display_relpath(hash),
        derived_marker_relpath(hash),
    ];
    for edge in EDGES.iter().chain(std::iter::once(&LARGE_EDGE)) {
        for extension in ["jpg", "webp"] {
            paths.push(derived_relpath(hash, *edge, extension));
        }
    }
    paths
}

fn smallest_meeting(source: &Source, manifest: &Manifest, want: &Want) -> Option<PathBuf> {
    manifest
        .copies
        .iter()
        .find(|copy| want.met_by(copy.width, copy.height))
        .map(|copy| copy.path(&source.root, &source.hash))
}

fn largest_copy(source: &Source, manifest: &Manifest) -> Option<PathBuf> {
    manifest
        .copies
        .iter()
        .max_by_key(|copy| copy.edge)
        .map(|copy| copy.path(&source.root, &source.hash))
}

#[derive(Debug, PartialEq, Eq)]
pub enum Pick {
    /// The smallest copy that fills the box.
    Copy(PathBuf),
    /// The original (or its display copy) is the right picture: the box is larger than every
    /// copy, or the image cannot have copies (animated, small, undecodable).
    Original,
    /// A card asked before the copies were built. It never waits for them: it shows what is
    /// already stored while the builder makes them.
    NotYet,
}

/// The picture for `want`. The image page (`Contain`) builds the copies first when the
/// background has not reached this image; a card (`Cover`) gets `NotYet` instead. `still_plain`
/// is asked before anything is written.
pub fn pick(source: &Source, want: &Want, still_plain: &dyn Fn() -> bool) -> Pick {
    pick_with(source, want, still_plain, want.fit != Fit::Cover)
}

/// `pick`, building the copies first for a card too: for one with no stored thumbnail to show
/// meanwhile, whose original may be far too large for a card.
pub fn pick_built(source: &Source, want: &Want, still_plain: &dyn Fn() -> bool) -> Pick {
    pick_with(source, want, still_plain, true)
}

fn pick_with(
    source: &Source,
    want: &Want,
    still_plain: &dyn Fn() -> bool,
    may_build: bool,
) -> Pick {
    if !may_derive(&source.mime_type) {
        return Pick::Original;
    }
    if source
        .expected_edges()
        .is_some_and(|edges| edges.is_empty())
    {
        return Pick::Original;
    }
    if !source.is_settled() {
        if !may_build {
            return Pick::NotYet;
        }
        if let Err(error) = build::ensure(source, &EDGES, build::Priority::Foreground, still_plain)
        {
            log::warn!("No display-sized copies for an image: {error}");
        }
    }
    let Some(manifest) = source.manifest() else {
        return Pick::Original;
    };
    if let Some(path) = smallest_meeting(source, &manifest, want) {
        return Pick::Copy(path);
    }
    // A very tall or wide picture can be narrower than a card in every copy; a slightly soft
    // card beats decoding a huge original for it.
    if want.fit == Fit::Cover && manifest.long_edge > LARGE_EDGE {
        return largest_copy(source, &manifest).map_or(Pick::Original, Pick::Copy);
    }
    let large_possible = !edges_below(manifest.long_edge, &[LARGE_EDGE]).is_empty();
    let has_large = manifest.copies.iter().any(|copy| copy.edge == LARGE_EDGE);
    if large_possible && !has_large {
        if let Err(error) = build::ensure(
            source,
            &[LARGE_EDGE],
            build::Priority::Foreground,
            still_plain,
        ) {
            log::warn!("No large display copy for an image: {error}");
        }
        return source
            .manifest()
            .and_then(|manifest| smallest_meeting(source, &manifest, want))
            .map_or(Pick::Original, Pick::Copy);
    }
    Pick::Original
}

/// Builds the background set for one image now (import and backfill).
pub fn settle(source: &Source, still_plain: &dyn Fn() -> bool) -> Result<(), String> {
    if !may_derive(&source.mime_type) || source.is_settled() {
        return Ok(());
    }
    build::ensure(source, &EDGES, build::Priority::Background, still_plain)
}

#[cfg(test)]
mod tests;
