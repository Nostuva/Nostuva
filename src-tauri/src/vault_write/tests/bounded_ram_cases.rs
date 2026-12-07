use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use super::lab::{blank, second_vault, with_file, Lab};
use crate::aggregate::{apply_memory_aggregate, FileRecord};
use crate::commands::spaces::protect::tests::fixture::{World, VAULT_PASSWORD};
use crate::testing::{magic_hits, magics_and};
use crate::vault_session::{card_view, unlock_space, MediaContext, Sessions};
use crate::vault_stream::UploadRequest;
use crate::vault_write::{
    collect_garbage_aged, create_memory, move_between_spaces, move_in_with_session,
    move_out_to_library, presealed_file, MemoryDraft, WriteContext,
};

const ROOT_ENV: &str = "NOSTUVA_B12_RAM_ROOT";
const VAULT_ENV: &str = "NOSTUVA_B12_RAM_VAULT";
const SECOND_ENV: &str = "NOSTUVA_B12_RAM_SECOND";
const PHASES_ENV: &str = "NOSTUVA_B12_RAM_PHASES";
const SECOND_PASSWORD: &str = "second synthetic password";
const MIB: u64 = 1024 * 1024;
const DEFAULT_VIDEO_MIB: u64 = 48;
const SIZE_ENV: &str = "NOSTUVA_B12_RAM_MIB";
const UPLOAD_CHUNK: u64 = MIB;
const PLAYER_REQUEST: u64 = 2 * MIB;
#[cfg(target_os = "linux")]
const GROWTH_LIMIT_KIB: u64 = 32 * 1024;
#[cfg(target_os = "linux")]
const PHASE_PREFIX: &str = "B12-RSS";
#[cfg(not(target_os = "linux"))]
const PHASE_PREFIX: &str = "B12-PHASE";
const READY: &str = "B12-READY";
const RELOCKED: &str = "B12-RELOCKED";
const VIDEO_SENTINEL: &str = "SENTINEL-9f3a71c2-VIDEO-FRAME";
const MP4_HEADER: &[u8] = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2mp41";

fn video_mib() -> u64 {
    std::env::var(SIZE_ENV)
        .ok()
        .and_then(|mib| mib.parse().ok())
        .unwrap_or(DEFAULT_VIDEO_MIB)
}

fn video_len() -> u64 {
    video_mib() * MIB
}

fn video_chunk(index: u64) -> Vec<u8> {
    let mut state = index.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut chunk = Vec::with_capacity(MIB as usize);
    if index == 0 {
        chunk.extend_from_slice(MP4_HEADER);
    }
    chunk.extend_from_slice(VIDEO_SENTINEL.as_bytes());
    while chunk.len() < MIB as usize {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let room = (MIB as usize - chunk.len()).min(8);
        chunk.extend_from_slice(&state.to_le_bytes()[..room]);
    }
    chunk
}

fn video_hash() -> String {
    let mut hasher = Sha256::new();
    for index in 0..video_mib() {
        hasher.update(video_chunk(index));
    }
    hex::encode(hasher.finalize())
}

fn video_range(start: u64, len: u64) -> Vec<u8> {
    let mut out = Vec::with_capacity(len as usize);
    let end = (start + len).min(video_len());
    let mut offset = start;
    while offset < end {
        let chunk = video_chunk(offset / MIB);
        let from = (offset % MIB) as usize;
        let take = ((end - offset) as usize).min(chunk.len() - from);
        out.extend_from_slice(&chunk[from..from + take]);
        offset += take as u64;
    }
    out
}

#[cfg(target_os = "linux")]
fn proc_status_kib(field: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix(field))
        .and_then(|rest| rest.trim_start_matches(':').split_whitespace().next())
        .and_then(|kib| kib.parse().ok())
        .unwrap()
}

#[cfg(target_os = "linux")]
fn reset_peak_rss() {
    std::fs::write("/proc/self/clear_refs", "5").unwrap();
}

#[cfg(target_os = "linux")]
async fn measured<T>(phase: &str, work: impl std::future::Future<Output = T>) -> T {
    reset_peak_rss();
    let started = Instant::now();
    let base = proc_status_kib("VmRSS");
    let value = work.await;
    let peak = proc_status_kib("VmHWM");
    println!(
        "{PHASE_PREFIX} phase={phase} base_kib={base} peak_kib={peak} growth_kib={} seconds={:.1}",
        peak.saturating_sub(base),
        started.elapsed().as_secs_f32()
    );
    value
}

#[cfg(not(target_os = "linux"))]
async fn measured<T>(phase: &str, work: impl std::future::Future<Output = T>) -> T {
    let started = Instant::now();
    let value = work.await;
    println!(
        "{PHASE_PREFIX} phase={phase} seconds={:.1}",
        started.elapsed().as_secs_f32()
    );
    value
}

fn video_record(name: &str) -> FileRecord {
    FileRecord {
        content_hash: video_hash(),
        mime_type: "video/mp4".to_string(),
        byte_size: video_len() as i64,
        width: None,
        height: None,
        original_name: Some(name.to_string()),
        created_at: 5,
        thumbnail: None,
    }
}

async fn upload_video(ctx: &WriteContext<'_>, sessions: &Sessions, vault_id: &str) -> String {
    let session = sessions.get(vault_id, None).unwrap();
    let request = UploadRequest {
        name: Some("clip.mp4".to_string()),
        mime_type: "video/mp4".to_string(),
        declared_len: video_len(),
    };
    let id = session
        .uploads
        .begin(session.key(), ctx.attachments(), request)
        .unwrap();
    for index in 0..video_len() / UPLOAD_CHUNK {
        let chunk = zeroize::Zeroizing::new(video_chunk(index));
        let session = session.clone();
        let id = id.clone();
        tokio::task::spawn_blocking(move || session.uploads.push(&id, chunk))
            .await
            .unwrap()
            .unwrap();
    }
    let finishing = session.clone();
    let finishing_id = id.clone();
    tokio::task::spawn_blocking(move || finishing.uploads.finish(&finishing_id))
        .await
        .unwrap()
        .unwrap();
    let file = presealed_file(session.uploads.claim(&id).unwrap());
    let mut aggregate = blank("video");
    aggregate.memory.title = Some("uploaded clip".to_string());
    let aggregate = with_file(aggregate, &file);
    create_memory(
        ctx,
        sessions,
        vault_id,
        None,
        MemoryDraft {
            aggregate,
            new_files: vec![file],
            tag_spellings: Vec::new(),
        },
    )
    .await
    .unwrap()
    .memory_ids
    .remove(0)
}

async fn library_video(world: &World) -> String {
    let record = video_record("library-clip.mp4");
    let mut aggregate = blank("video");
    aggregate.memory.id = "library-video-memory".to_string();
    aggregate.memory.title = Some("library clip".to_string());
    let aggregate = with_file(aggregate, &super::lab::portable_record(record));
    let mut conn = world.pool.acquire().await.unwrap();
    let report = apply_memory_aggregate(&mut conn, &aggregate).await.unwrap();
    assert_eq!(report.missing_file_hashes.len(), 1);
    let relpath: String =
        sqlx::query_scalar("SELECT storage_relpath FROM attachments WHERE content_hash = $1")
            .bind(video_hash())
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    let target = world.dirs.attachments.join(relpath);
    std::fs::create_dir_all(target.parent().unwrap()).unwrap();
    let mut file = std::fs::File::create(target).unwrap();
    for index in 0..video_mib() {
        file.write_all(&video_chunk(index)).unwrap();
    }
    "library-video-memory".to_string()
}

async fn play(sessions: &Sessions, vault_id: &str, memory_id: &str, ctx: &MediaContext<'_>) {
    let session = sessions.get(vault_id, None).unwrap();
    let memory = session.projection.get(memory_id).unwrap();
    let media_id = card_view(memory).attachments.remove(0).id;

    let mut hasher = Sha256::new();
    let mut offset = 0;
    while offset < video_len() {
        let header = format!("bytes={offset}-{}", offset + PLAYER_REQUEST - 1);
        let slice = session
            .read_media(ctx, &media_id, Some(&header))
            .await
            .unwrap();
        hasher.update(&slice.bytes[..]);
        offset += slice.bytes.len() as u64;
    }
    assert_eq!(hex::encode(hasher.finalize()), video_hash());

    let mut seekers = Vec::new();
    for seeker in 0..4u64 {
        let session = session.clone();
        let media_id = media_id.clone();
        let attachments = ctx.attachments_dir.to_path_buf();
        seekers.push(tokio::spawn(async move {
            let ctx = MediaContext {
                attachments_dir: &attachments,
            };
            for seek in 0..6u64 {
                let start =
                    (seeker * 997 + seek * 31_337) * 65_521 % (video_len() - PLAYER_REQUEST);
                let header = format!("bytes={start}-{}", start + PLAYER_REQUEST - 1);
                let slice = session
                    .read_media(&ctx, &media_id, Some(&header))
                    .await
                    .unwrap();
                assert_eq!(&slice.bytes[..], &video_range(start, PLAYER_REQUEST)[..]);
            }
        }));
    }
    for seeker in seekers {
        seeker.await.unwrap();
    }

    let unranged = session.read_media(ctx, &media_id, None).await.unwrap();
    assert!(unranged.bytes.len() as u64 <= crate::vault_session::MAX_RANGE_BYTES);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "pre-release helper: child entry of the two bounded-RAM parents, a no-op without the NOSTUVA_B12_RAM_* variables"]
async fn big_video_child() {
    let (Ok(root), Ok(vault_id), Ok(second_id)) = (
        std::env::var(ROOT_ENV),
        std::env::var(VAULT_ENV),
        std::env::var(SECOND_ENV),
    ) else {
        return;
    };
    let phases = std::env::var(PHASES_ENV).unwrap_or_default();
    let phases: Vec<&str> = phases.split(',').collect();
    let world = World::open(Path::new(&root)).await;
    let sessions = Sessions::default();
    let device = crate::sync::versions::DeviceId::parse("test-device-a").unwrap();
    let ctx = WriteContext {
        pool: &world.pool,
        dirs: &world.dirs,
        device: &device,
    };
    let media = MediaContext {
        attachments_dir: &world.dirs.attachments,
    };
    let first = unlock_space(&sessions, &world.pool, &vault_id, VAULT_PASSWORD)
        .await
        .unwrap();
    let second = unlock_space(&sessions, &world.pool, &second_id, SECOND_PASSWORD)
        .await
        .unwrap();
    let mut current_space = vault_id.clone();
    let mut current_memory = String::new();

    if phases.contains(&"upload") {
        current_memory = measured("upload-200mb", upload_video(&ctx, &sessions, &vault_id)).await;
    }
    if phases.contains(&"play") {
        measured(
            "play-200mb",
            play(&sessions, &current_space, &current_memory, &media),
        )
        .await;
    }
    if phases.contains(&"movein") {
        let memory_id = library_video(&world).await;
        let plain_path: String =
            sqlx::query_scalar("SELECT storage_relpath FROM attachments WHERE content_hash = $1")
                .bind(video_hash())
                .fetch_one(&world.pool)
                .await
                .unwrap();
        measured("move-in-200mb", async {
            move_in_with_session(
                &ctx,
                &sessions,
                &vault_id,
                None,
                std::slice::from_ref(&memory_id),
            )
            .await
            .unwrap();
        })
        .await;
        assert!(!world.dirs.attachments.join(plain_path).exists());
        current_memory = memory_id;
        measured(
            "play-moved-in-200mb",
            play(&sessions, &current_space, &current_memory, &media),
        )
        .await;
    }
    if phases.contains(&"between") {
        let outcome = measured("move-between-200mb", async {
            move_between_spaces(
                &ctx,
                &sessions,
                &current_space,
                Some(first.epoch),
                &second_id,
                Some(second.epoch),
                std::slice::from_ref(&current_memory),
            )
            .await
            .unwrap()
        })
        .await;
        current_space = second_id.clone();
        current_memory = outcome.moved[0].1.clone();
        measured(
            "play-after-move-200mb",
            play(&sessions, &current_space, &current_memory, &media),
        )
        .await;
    }
    if phases.contains(&"gc") {
        let collected = measured("collect-garbage", async {
            collect_garbage_aged(&ctx, &sessions, &vault_id, None, Duration::ZERO)
                .await
                .unwrap()
        })
        .await;
        println!(
            "B12-GC removed_blobs={} removed_objects={}",
            collected.removed_blobs.len(),
            collected.removed_objects.len()
        );
    }
    if phases.contains(&"moveout") {
        let outcome = measured("move-out-200mb", async {
            move_out_to_library(
                &ctx,
                &sessions,
                &current_space,
                None,
                std::slice::from_ref(&current_memory),
            )
            .await
            .unwrap()
        })
        .await;
        let relpath: String = sqlx::query_scalar(
            "SELECT a.storage_relpath FROM attachments a
             JOIN memory_attachments ma ON ma.attachment_id = a.id WHERE ma.memory_id = $1",
        )
        .bind(&outcome.moved[0].1)
        .fetch_one(&world.pool)
        .await
        .unwrap();
        let mut hashing = crate::vault_stream::HashingReader::new(
            std::fs::File::open(world.dirs.attachments.join(relpath)).unwrap(),
        );
        std::io::copy(&mut hashing, &mut std::io::sink()).unwrap();
        assert_eq!(hashing.finish(), video_hash());
    }

    println!("{READY}");
    let mut command = String::new();
    std::io::stdin().read_line(&mut command).unwrap();
    sessions.release_all();
    println!("{RELOCKED}");
    tokio::time::sleep(Duration::from_secs(3600)).await;
}

struct Child {
    process: std::process::Child,
    lines: mpsc::Receiver<String>,
    seen: Vec<String>,
}

impl Child {
    fn start(lab: &Lab, second_id: &str, phases: &str) -> Child {
        let mut process = Command::new(std::env::current_exe().unwrap())
            .args([
                "vault_write::tests::bounded_ram_cases::big_video_child",
                "--exact",
                "--include-ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(ROOT_ENV, &lab.world.root)
            .env(VAULT_ENV, &lab.vault_id)
            .env(SECOND_ENV, second_id)
            .env(PHASES_ENV, phases)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let stdout = process.stdout.take().unwrap();
        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = sender.send(line);
            }
        });
        Child {
            process,
            lines,
            seen: Vec::new(),
        }
    }

    fn wait_for(&mut self, marker: &str) {
        let deadline = Instant::now() + Duration::from_secs(600);
        while Instant::now() < deadline {
            match self.lines.recv_timeout(Duration::from_secs(5)) {
                Ok(line) => {
                    let found = line.contains(marker);
                    self.seen.push(line);
                    if found {
                        return;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        panic!(
            "the child never printed {marker}; it printed {:#?}",
            self.seen
        );
    }

    fn relock(&mut self) {
        let stdin = self.process.stdin.as_mut().unwrap();
        writeln!(stdin, "relock").unwrap();
        stdin.flush().unwrap();
        self.wait_for(RELOCKED);
    }

    fn kill(mut self) -> Vec<String> {
        self.process.kill().unwrap();
        self.process.wait().unwrap();
        self.seen
    }
}

fn phase_lines(lines: &[String]) -> Vec<&str> {
    lines
        .iter()
        .filter_map(|line| line.find(PHASE_PREFIX).map(|at| &line[at..]))
        .collect()
}

fn phase_field(line: &str, name: &str) -> String {
    line.split_whitespace()
        .find_map(|part| part.strip_prefix(name))
        .unwrap()
        .to_string()
}

fn completed_phases(lines: &[String]) -> Vec<String> {
    phase_lines(lines)
        .into_iter()
        .map(|line| phase_field(line, "phase="))
        .collect()
}

#[cfg(target_os = "linux")]
fn growth_by_phase(lines: &[String]) -> Vec<(String, u64)> {
    phase_lines(lines)
        .into_iter()
        .map(|line| {
            (
                phase_field(line, "phase="),
                phase_field(line, "growth_kib=").parse().unwrap(),
            )
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn assert_bounded(lines: &[String]) {
    for (phase, kib) in &growth_by_phase(lines) {
        assert!(
            *kib <= GROWTH_LIMIT_KIB,
            "{phase} grew the process by {kib} KiB (limit {GROWTH_LIMIT_KIB} KiB) for a {} MiB video", video_mib()
        );
    }
}

#[cfg(not(target_os = "linux"))]
fn assert_bounded(_lines: &[String]) {}

fn assert_phases(lines: &[String], expected_phases: usize) {
    assert_eq!(completed_phases(lines).len(), expected_phases, "{lines:#?}");
    assert_bounded(lines);
    for line in lines
        .iter()
        .filter(|line| line.contains(PHASE_PREFIX) || line.contains("B12-GC"))
    {
        eprintln!("{line}");
    }
}

fn assert_no_plaintext(lab: &Lab, when: &str) {
    let video_fixture = video_chunk(0);
    let probes = magics_and("video fixture", &video_fixture);
    assert_eq!(
        lab.world.sentinel_hits(),
        Vec::<String>::new(),
        "sentinel {when}"
    );
    assert_eq!(
        magic_hits(&lab.world.root, &probes),
        Vec::<String>::new(),
        "file magic {when}"
    );
}

#[tokio::test]
#[ignore = "pre-release: child process seals, plays, moves and collects a 48 MiB video (NOSTUVA_B12_RAM_MIB=200 for 200 MiB) and its RSS growth must stay within 32 MiB"]
async fn a_200_mb_video_is_sealed_moved_and_played_with_bounded_ram_and_leaves_no_plaintext() {
    if std::env::var(ROOT_ENV).is_ok() {
        return;
    }
    let lab = Lab::protected().await;
    let second_id = second_vault(&lab, SECOND_PASSWORD).await;
    let mut child = Child::start(&lab, &second_id, "upload,play,movein,between,gc");

    child.wait_for(READY);
    assert_no_plaintext(&lab, "while unlocked");
    child.relock();
    assert_no_plaintext(&lab, "after relock");
    let lines = child.kill();
    assert_no_plaintext(&lab, "after kill -9");

    assert_phases(&lines, 7);
    assert!(completed_phases(&lines)
        .iter()
        .any(|phase| phase == "upload-200mb"));
    let cleaned = lines.iter().any(|line| {
        line.starts_with("B12-GC removed_blobs=") && !line.contains("removed_objects=0")
    });
    assert!(
        cleaned,
        "garbage collection freed the superseded objects: {lines:#?}"
    );
}

#[tokio::test]
#[ignore = "pre-release: child process streams a 48 MiB vault video to the library (NOSTUVA_B12_RAM_MIB=200 for 200 MiB) and its RSS growth must stay within 32 MiB"]
async fn a_200_mb_video_moved_out_of_a_vault_is_streamed_to_the_library_with_bounded_ram() {
    if std::env::var(ROOT_ENV).is_ok() {
        return;
    }
    let lab = Lab::protected().await;
    let second_id = second_vault(&lab, SECOND_PASSWORD).await;
    let mut child = Child::start(&lab, &second_id, "upload,moveout");

    child.wait_for(READY);
    let lines = child.kill();

    assert_phases(&lines, 2);
}
