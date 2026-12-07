use super::{build, may_derive, settle, Source};
use crate::storage_paths::attachment_relpath;
use sqlx::SqlitePool;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tauri::AppHandle;

/// Waits this long after launch before walking the library, so startup and the first screen
/// keep the CPU.
const BACKFILL_DELAY: Duration = Duration::from_secs(20);
const PAUSE_BETWEEN: Duration = Duration::from_millis(40);
/// A build starts only once the windows have asked for no file for this long: while the user
/// scrolls, searches or opens something, the cards show their stored thumbnails instead.
pub(super) const QUIET: Duration = Duration::from_millis(500);
/// Images asked for by a window, kept ahead of the walk; older asks wait for the walk or for
/// the card to ask again.
pub(super) const ASKED_LIMIT: usize = 64;
/// Originals with a longer edge take seconds to copy (a 1,179 MP one about 13 s), and the
/// image page waits for that, while a card asking meanwhile only shows its thumbnail a while
/// longer. So the walk builds these before any ask.
pub(super) const HEAVY_EDGE: u32 = 10_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub hash: String,
    pub mime_type: String,
    pub long_edge: Option<u32>,
}

/// The heaviest originals come first, then images shown, newest first (the card that asked last
/// is the one on screen), then images just stored, then the rest of the walk.
#[derive(Default)]
pub(super) struct Queue {
    heavy: VecDeque<Job>,
    asked: VecDeque<Job>,
    stored: VecDeque<Job>,
    walk: VecDeque<Job>,
}

fn is_heavy(job: &Job) -> bool {
    job.long_edge.is_some_and(|edge| edge > HEAVY_EDGE)
}

impl Queue {
    pub(super) fn store(&mut self, job: Job) {
        if is_heavy(&job) {
            self.heavy.push_back(job);
        } else {
            self.stored.push_back(job);
        }
    }

    pub(super) fn ask(&mut self, job: Job) {
        self.asked.retain(|queued| queued.hash != job.hash);
        self.asked.push_back(job);
        if self.asked.len() > ASKED_LIMIT {
            self.asked.pop_front();
        }
    }

    pub(super) fn walk(&mut self, jobs: Vec<Job>) {
        let (heavy, rest): (Vec<Job>, Vec<Job>) = jobs.into_iter().partition(is_heavy);
        self.heavy.extend(heavy);
        self.walk.extend(rest);
    }

    pub(super) fn next(&mut self) -> Option<Job> {
        self.heavy
            .pop_front()
            .or_else(|| self.asked.pop_back())
            .or_else(|| self.stored.pop_front())
            .or_else(|| self.walk.pop_front())
    }

    fn is_empty(&self) -> bool {
        self.heavy.is_empty()
            && self.asked.is_empty()
            && self.stored.is_empty()
            && self.walk.is_empty()
    }
}

struct Shared {
    queue: Mutex<Queue>,
    filled: Condvar,
    running: AtomicBool,
}

fn shared() -> &'static Shared {
    static SHARED: OnceLock<Shared> = OnceLock::new();
    SHARED.get_or_init(|| Shared {
        queue: Mutex::default(),
        filled: Condvar::new(),
        running: AtomicBool::new(false),
    })
}

fn queue() -> MutexGuard<'static, Queue> {
    shared().queue.lock().unwrap_or_else(|e| e.into_inner())
}

/// Queues a newly stored image ahead of the walk. Does nothing where the builder does not run
/// (mobile, tests).
pub fn enqueue(job: Job) {
    push(job, Queue::store);
}

/// Queues an image a card showed before its copies existed.
pub fn ask(job: Job) {
    push(job, Queue::ask);
}

fn push(job: Job, into: fn(&mut Queue, Job)) {
    if !may_derive(&job.mime_type) || !shared().running.load(Ordering::Acquire) {
        return;
    }
    into(&mut queue(), job);
    shared().filled.notify_one();
}

fn clock() -> Instant {
    static STARTED: OnceLock<Instant> = OnceLock::new();
    *STARTED.get_or_init(Instant::now)
}

static LAST_REQUEST_MS: AtomicU64 = AtomicU64::new(0);

/// Marks that a window is loading a file right now.
pub fn note_activity() {
    let now = clock().elapsed().as_millis() as u64;
    LAST_REQUEST_MS.fetch_max(now, Ordering::AcqRel);
}

pub(super) fn quiet_left(last_request_ms: u64, now_ms: u64) -> Duration {
    let since = Duration::from_millis(now_ms.saturating_sub(last_request_ms));
    QUIET.saturating_sub(since)
}

fn wait_until_quiet() {
    loop {
        build::pause_for_foreground();
        let now = clock().elapsed().as_millis() as u64;
        let left = quiet_left(LAST_REQUEST_MS.load(Ordering::Acquire), now);
        if left.is_zero() {
            return;
        }
        std::thread::sleep(left);
    }
}

fn wait_for_work() {
    let mut queued = queue();
    while queued.is_empty() {
        queued = shared()
            .filled
            .wait(queued)
            .unwrap_or_else(|e| e.into_inner());
    }
}

/// The next image to build, taken only once the user is not waiting for anything, so the job
/// asked for last while they scrolled is the one picked.
fn next_job() -> Job {
    loop {
        wait_for_work();
        wait_until_quiet();
        if let Some(job) = queue().next() {
            return job;
        }
    }
}

/// Starts the background builder: images queued at import or by a window and, after a delay,
/// every plain image of the library that still lacks its copies.
pub fn start(app: AppHandle) {
    clock();
    shared().running.store(true, Ordering::Release);
    let worker_app = app.clone();
    let spawned = std::thread::Builder::new()
        .name("derived-images".into())
        .spawn(move || run(worker_app));
    if let Err(error) = spawned {
        shared().running.store(false, Ordering::Release);
        log::warn!("Derived image builder did not start: {error}");
        return;
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(BACKFILL_DELAY).await;
        let Ok(pool) = crate::db::get_pool(&app) else {
            return;
        };
        match backfill_jobs(&pool).await {
            Ok(jobs) => {
                log::info!("derived copies: {} images to check", jobs.len());
                queue().walk(jobs);
                shared().filled.notify_one();
            }
            Err(error) => log::warn!("Derived image backfill query failed: {error}"),
        }
    });
}

/// Largest first: a missing copy costs a card nothing (it shows the stored thumbnail), but the
/// image page builds one before it answers, which takes seconds for the largest originals.
pub(super) async fn backfill_jobs(pool: &SqlitePool) -> Result<Vec<Job>, sqlx::Error> {
    let smallest = i64::from(super::EDGES[0]);
    let rows: Vec<(String, String, Option<i64>, Option<i64>)> = sqlx::query_as(
        "SELECT a.content_hash, a.mime_type, a.width, a.height FROM attachments a
          WHERE a.mime_type LIKE 'image/%'
            AND NOT EXISTS (SELECT 1 FROM held_attachments h WHERE h.attachment_id = a.id)
            AND (a.width IS NULL OR a.height IS NULL OR max(a.width, a.height) > $1)
          ORDER BY coalesce(a.width * a.height, 0) DESC, a.created_at DESC",
    )
    .bind(smallest)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter(|(_, mime, _, _)| may_derive(mime))
        .map(|(hash, mime_type, width, height)| Job {
            hash,
            mime_type,
            long_edge: long_edge(width, height),
        })
        .collect())
}

pub fn long_edge(width: Option<i64>, height: Option<i64>) -> Option<u32> {
    let long = width?.max(height?);
    u32::try_from(long).ok().filter(|long| *long > 0)
}

/// True while `hash` belongs to a plain attachment that no vault holds: the only kind that may
/// have plaintext copies on disk.
pub async fn is_plain(pool: &SqlitePool, hash: &str) -> bool {
    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM attachments a WHERE a.content_hash = $1
            AND NOT EXISTS (SELECT 1 FROM held_attachments h WHERE h.attachment_id = a.id))",
    )
    .bind(hash)
    .fetch_one(pool)
    .await
    .unwrap_or(false)
}

#[cfg(unix)]
fn lower_priority() {
    #[cfg(target_os = "macos")]
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_UTILITY, 0);
    }
    #[cfg(target_os = "linux")]
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
    }
}

#[cfg(not(unix))]
fn lower_priority() {}

fn build_one(app: &AppHandle, root: &Path, job: Job) {
    let source = Source {
        original: root.join(attachment_relpath(&job.hash, &job.mime_type)),
        root: root.to_path_buf(),
        hash: job.hash,
        mime_type: job.mime_type,
        long_edge: job.long_edge,
    };
    if source.is_settled() {
        return;
    }
    let Ok(pool) = crate::db::get_pool(app) else {
        return;
    };
    let still_plain = || tauri::async_runtime::block_on(is_plain(&pool, &source.hash));
    if !still_plain() || !source.original.is_file() {
        return;
    }
    if let Err(error) = settle(&source, &still_plain) {
        log::warn!("Derived copies were not built: {error}");
    }
    std::thread::sleep(PAUSE_BETWEEN);
}

fn run(app: AppHandle) {
    lower_priority();
    let Ok(root) = crate::db::get_attachments_dir(&app) else {
        shared().running.store(false, Ordering::Release);
        return;
    };
    loop {
        let job = next_job();
        build_one(&app, &root, job);
    }
}
