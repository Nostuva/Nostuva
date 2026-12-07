use super::progress::{Report, Silent, Stage};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const MAX_FILES: usize = 100_000;
const MAX_TOTAL_BYTES: u64 = 100 * 1024 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Serialize, Deserialize)]
pub struct Manifest {
    pub format: u32,
    pub schema_version: i64,
    pub files: Vec<Entry>,
}

pub fn safe_relpath(name: &str) -> Result<(), String> {
    let path = Path::new(name);
    if name.is_empty()
        || name.contains('\\')
        || path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(format!("Invalid attachment path: {name}"));
    }
    Ok(())
}

struct Tally<'a> {
    report: &'a dyn Report,
    stage: Stage,
    done: u64,
    total: u64,
}

impl Tally<'_> {
    fn advance(&mut self, bytes: u64) -> Result<(), String> {
        self.done += bytes;
        self.report.report(self.stage, self.done, self.total)
    }
}

fn add_file(
    zip: &mut ZipWriter<File>,
    name: &str,
    path: &Path,
    method: CompressionMethod,
    tally: &mut Tally,
) -> Result<Entry, String> {
    let mut source =
        File::open(path).map_err(|e| format!("Missing file {}: {e}", path.display()))?;
    if !source.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err(format!("Not a regular file: {}", path.display()));
    }
    zip.start_file(name, SimpleFileOptions::default().compression_method(method))
        .map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut size = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let len = source.read(&mut buffer).map_err(|e| e.to_string())?;
        if len == 0 {
            break;
        }
        hasher.update(&buffer[..len]);
        zip.write_all(&buffer[..len]).map_err(|e| e.to_string())?;
        size += len as u64;
        tally.advance(len as u64)?;
    }
    Ok(Entry {
        name: name.to_string(),
        size,
        sha256: hex::encode(hasher.finalize()),
    })
}

#[cfg(test)]
pub fn create(
    database: &Path,
    attachments: &Path,
    paths: &[String],
    schema_version: i64,
    destination: &Path,
) -> Result<Manifest, String> {
    create_reporting(
        database,
        attachments,
        paths,
        schema_version,
        destination,
        &Silent,
    )
}

fn file_len(path: &Path) -> u64 {
    fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
}

pub fn create_reporting(
    database: &Path,
    attachments: &Path,
    paths: &[String],
    schema_version: i64,
    destination: &Path,
    report: &dyn Report,
) -> Result<Manifest, String> {
    if paths.len() >= MAX_FILES {
        return Err("Too many attachments".to_string());
    }
    let mut tally = Tally {
        report,
        stage: Stage::Packing,
        done: 0,
        total: file_len(database)
            + paths
                .iter()
                .map(|path| file_len(&attachments.join(path)))
                .sum::<u64>(),
    };
    let mut zip = ZipWriter::new(File::create(destination).map_err(|e| e.to_string())?);
    let mut files = vec![add_file(
        &mut zip,
        "database.sqlite",
        database,
        CompressionMethod::Deflated,
        &mut tally,
    )?];
    let mut unique = HashSet::new();
    let canonical_root = attachments.canonicalize().ok();
    for path in paths {
        safe_relpath(path)?;
        if !unique.insert(path) {
            continue;
        }
        let disk_path = attachments.join(path);
        let canonical = disk_path.canonicalize().map_err(|e| e.to_string())?;
        if !canonical_root
            .as_ref()
            .is_some_and(|root| canonical.starts_with(root))
        {
            return Err(format!("Attachment escapes storage directory: {path}"));
        }
        files.push(add_file(
            &mut zip,
            &format!("attachments/{path}"),
            &disk_path,
            CompressionMethod::Stored,
            &mut tally,
        )?);
    }
    let manifest = Manifest {
        format: 1,
        schema_version,
        files,
    };
    let data = serde_json::to_vec(&manifest).map_err(|e| e.to_string())?;
    zip.start_file(
        "manifest.json",
        SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
    )
    .map_err(|e| e.to_string())?;
    zip.write_all(&data).map_err(|e| e.to_string())?;
    zip.finish().map_err(|e| e.to_string())?;
    Ok(manifest)
}

pub fn extract(source: &Path, destination: &Path) -> Result<Manifest, String> {
    extract_reporting(source, destination, &Silent)
}

pub fn extract_reporting(
    source: &Path,
    destination: &Path,
    report: &dyn Report,
) -> Result<Manifest, String> {
    let mut zip = ZipArchive::new(File::open(source).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Invalid archive: {e}"))?;
    if zip.len() < 2 || zip.len() > MAX_FILES + 2 {
        return Err("Unexpected archive entry count".to_string());
    }
    let manifest: Manifest = {
        let mut file = zip.by_name("manifest.json").map_err(|e| e.to_string())?;
        if file.size() > 16 * 1024 * 1024 {
            return Err("Manifest is too large".to_string());
        }
        let mut data = Vec::new();
        file.read_to_end(&mut data).map_err(|e| e.to_string())?;
        serde_json::from_slice(&data).map_err(|e| format!("Invalid manifest: {e}"))?
    };
    if manifest.format != 1 || manifest.files.len() + 1 != zip.len() {
        return Err("Unsupported or incomplete archive".to_string());
    }
    let mut names = HashSet::new();
    let mut total = 0u64;
    for entry in &manifest.files {
        let name = &entry.name;
        if name != "database.sqlite" {
            let relpath = name
                .strip_prefix("attachments/")
                .ok_or("Unexpected archive path")?;
            safe_relpath(relpath)?;
        }
        if !names.insert(name.as_str()) || entry.sha256.len() != 64 {
            return Err("Duplicate or invalid manifest entry".to_string());
        }
        total = total
            .checked_add(entry.size)
            .ok_or("Archive is too large")?;
        if total > MAX_TOTAL_BYTES {
            return Err("Archive exceeds safety limit".to_string());
        }
    }
    if !names.contains("database.sqlite") {
        return Err("Archive has no database".to_string());
    }
    let mut tally = Tally {
        report,
        stage: Stage::Verifying,
        done: 0,
        total,
    };
    let listed: HashMap<&str, &Entry> = manifest
        .files
        .iter()
        .map(|entry| (entry.name.as_str(), entry))
        .collect();
    for index in 0..zip.len() {
        let mut file = zip.by_index(index).map_err(|e| e.to_string())?;
        let file_name = file.name().map_err(|e| e.to_string())?.into_owned();
        if file_name == "manifest.json" {
            continue;
        }
        let entry = listed
            .get(file_name.as_str())
            .ok_or("Unlisted archive entry")?;
        if file.size() != entry.size
            || !file.is_file()
            || file.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000)
        {
            return Err("Unexpected file type or size".to_string());
        }
        let path = destination.join(&entry.name);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut output = File::create(&path).map_err(|e| e.to_string())?;
        let mut limited = (&mut file).take(entry.size + 1);
        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 64 * 1024];
        let mut size = 0u64;
        loop {
            let len = limited.read(&mut buffer).map_err(|e| e.to_string())?;
            if len == 0 {
                break;
            }
            size += len as u64;
            hasher.update(&buffer[..len]);
            output
                .write_all(&buffer[..len])
                .map_err(|e| e.to_string())?;
            tally.advance(len as u64)?;
        }
        if size != entry.size || hex::encode(hasher.finalize()) != entry.sha256 {
            return Err(format!("Archive integrity check failed for {}", entry.name));
        }
        output.sync_all().map_err(|e| e.to_string())?;
    }
    Ok(manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_must_be_relative_and_traversal_free() {
        for bad in ["../private", "/absolute", "a/../b", "a\\b", "", "."] {
            assert!(safe_relpath(bad).is_err(), "{bad}");
        }
        assert!(safe_relpath("ab/cd/ef.bin").is_ok());
    }
}
