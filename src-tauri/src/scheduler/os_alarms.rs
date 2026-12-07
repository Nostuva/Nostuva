use std::collections::{HashMap, HashSet};
use std::path::Path;

use sqlx::{Row, SqlitePool};
use tokio::sync::Mutex;

use crate::scheduler::notifications::{build_content, channel_for_reminder};

pub const MAX_OS_ALARMS: i64 = 64;
pub const OS_ALARM_GRACE_MS: i64 = 60_000;
const MIN_LEAD_MS: i64 = 5_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsAlarm {
    pub id: i32,
    pub fire_at: i64,
    pub memory_id: Option<String>,
    pub title: String,
    pub body: String,
    pub channel: String,
    pub thumbnail: Option<String>,
}

pub trait AlarmBackend: Send + Sync {
    fn schedule(&self, alarm: &OsAlarm) -> Result<(), String>;
    fn cancel(&self, ids: &[i32]) -> Result<(), String>;
    fn pending(&self) -> Result<Vec<OsAlarm>, String>;
    fn exact_alarms_allowed(&self) -> bool;
    fn request_exact_alarms(&self) -> Result<(), String>;
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct ReconcileReport {
    pub scheduled: usize,
    pub cancelled: usize,
}

pub struct OsAlarms {
    backend: Box<dyn AlarmBackend>,
    last_exact: Mutex<Option<bool>>,
}

struct UpcomingReminder {
    occurrence_id: String,
    memory_id: String,
    fire_at: i64,
    os_alarm_id: Option<i64>,
    content_mode: String,
    custom_title: Option<String>,
    custom_body: Option<String>,
    channel: String,
    schedule_kind: String,
}

impl OsAlarms {
    pub fn new(backend: Box<dyn AlarmBackend>) -> Self {
        Self {
            backend,
            last_exact: Mutex::new(None),
        }
    }

    pub fn installed_ids(&self) -> Result<HashSet<i32>, String> {
        Ok(self.backend.pending()?.into_iter().map(|a| a.id).collect())
    }

    pub fn cancel(&self, ids: &[i32]) -> Result<(), String> {
        self.backend.cancel(ids)
    }

    pub fn request_exact_alarms_if_denied(&self) {
        if self.backend.exact_alarms_allowed() {
            return;
        }
        if let Err(e) = self.backend.request_exact_alarms() {
            log::warn!("Could not ask for exact alarm access: {e}");
        }
    }

    pub async fn reconcile(
        &self,
        pool: &SqlitePool,
        attachments_dir: Option<&Path>,
        now_ms: i64,
    ) -> Result<ReconcileReport, String> {
        let mut last_exact = self.last_exact.lock().await;
        let exact = self.backend.exact_alarms_allowed();
        let reschedule_all = *last_exact != Some(exact);

        let upcoming = load_upcoming(pool, now_ms).await?;
        let live_due = load_live_due(pool, now_ms).await?;
        let installed: HashMap<i32, OsAlarm> = self
            .backend
            .pending()?
            .into_iter()
            .map(|alarm| (alarm.id, alarm))
            .collect();

        let mut taken = load_assigned_alarm_ids(pool).await?;
        taken.extend(installed.keys().copied());

        let mut wanted: Vec<(UpcomingReminder, OsAlarm)> = Vec::new();
        for reminder in upcoming {
            let content = match build_content(
                pool,
                attachments_dir,
                &reminder.memory_id,
                &reminder.content_mode,
                reminder.custom_title.as_deref(),
                reminder.custom_body.as_deref(),
            )
            .await
            {
                Ok(content) => content,
                Err(e) => {
                    log::warn!("Skipping OS alarm for {}: {e}", reminder.occurrence_id);
                    continue;
                }
            };
            let id = match reminder.os_alarm_id {
                Some(id) => id as i32,
                None => allocate_alarm_id(&reminder.occurrence_id, &mut taken),
            };
            let alarm = OsAlarm {
                id,
                fire_at: reminder.fire_at,
                memory_id: Some(reminder.memory_id.clone()),
                title: content.title,
                body: content.body,
                channel: channel_for_reminder(&reminder.schedule_kind, &reminder.channel),
                thumbnail: content
                    .attachment_path
                    .map(|path| path.to_string_lossy().into_owned()),
            };
            wanted.push((reminder, alarm));
        }

        let keep: HashSet<i32> = wanted
            .iter()
            .map(|(_, alarm)| alarm.id)
            .chain(live_due.iter().map(|(_, alarm_id)| *alarm_id))
            .collect();
        let stale: Vec<i32> = installed
            .keys()
            .copied()
            .filter(|id| !keep.contains(id))
            .collect();
        let mut report = ReconcileReport::default();
        if !stale.is_empty() {
            self.backend.cancel(&stale)?;
            report.cancelled = stale.len();
        }

        let mut handed_over: HashSet<String> = HashSet::new();
        for (reminder, alarm) in &wanted {
            let unchanged = !reschedule_all && installed.get(&alarm.id) == Some(alarm);
            if !unchanged {
                if let Err(e) = self.backend.schedule(alarm) {
                    log::warn!(
                        "Could not schedule OS alarm for {}: {e}",
                        reminder.occurrence_id
                    );
                    continue;
                }
                report.scheduled += 1;
            }
            handed_over.insert(reminder.occurrence_id.clone());
            if reminder.os_alarm_id != Some(alarm.id as i64) {
                set_alarm_marker(pool, &reminder.occurrence_id, Some(alarm.id)).await?;
            }
        }

        let settled_by_engine = live_due.into_iter().map(|(occurrence_id, _)| occurrence_id);
        handed_over.extend(settled_by_engine);
        clear_stale_markers(pool, &handed_over).await?;
        *last_exact = Some(exact);
        Ok(report)
    }
}

fn stable_alarm_id(occurrence_id: &str) -> i32 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in occurrence_id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    (hash % i32::MAX as u64) as i32 + 1
}

fn allocate_alarm_id(occurrence_id: &str, taken: &mut HashSet<i32>) -> i32 {
    let mut id = stable_alarm_id(occurrence_id);
    while taken.contains(&id) {
        id = if id == i32::MAX { 1 } else { id + 1 };
    }
    taken.insert(id);
    id
}

async fn load_upcoming(pool: &SqlitePool, now_ms: i64) -> Result<Vec<UpcomingReminder>, String> {
    let rows = sqlx::query(
        r#"SELECT o.id, o.memory_id, o.fire_at, o.os_alarm_id,
                  s.content_mode, s.custom_title, s.custom_body, s.channel,
                  s.kind AS schedule_kind
           FROM schedule_occurrences o
           JOIN memory_schedules s ON s.id = o.schedule_id
           JOIN memories m ON m.id = o.memory_id
           WHERE o.kind = 'reminder' AND o.status = 'pending' AND o.fire_at > $1
             AND s.enabled = 1 AND m.deleted_at IS NULL
           ORDER BY o.fire_at ASC
           LIMIT $2"#,
    )
    .bind(now_ms + MIN_LEAD_MS)
    .bind(MAX_OS_ALARMS)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to load upcoming reminders: {e}"))?;

    Ok(rows
        .iter()
        .map(|row| UpcomingReminder {
            occurrence_id: row.get("id"),
            memory_id: row.get("memory_id"),
            fire_at: row.get("fire_at"),
            os_alarm_id: row.get("os_alarm_id"),
            content_mode: row.get("content_mode"),
            custom_title: row.get("custom_title"),
            custom_body: row.get("custom_body"),
            channel: row.get("channel"),
            schedule_kind: row.get("schedule_kind"),
        })
        .collect())
}

async fn load_live_due(pool: &SqlitePool, now_ms: i64) -> Result<Vec<(String, i32)>, String> {
    let rows = sqlx::query(
        r#"SELECT o.id, o.os_alarm_id
           FROM schedule_occurrences o
           JOIN memory_schedules s ON s.id = o.schedule_id
           JOIN memories m ON m.id = o.memory_id
           WHERE o.kind = 'reminder' AND o.status = 'pending' AND o.fire_at <= $1
             AND o.os_alarm_id IS NOT NULL AND s.enabled = 1 AND m.deleted_at IS NULL"#,
    )
    .bind(now_ms + MIN_LEAD_MS)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to load due OS alarms: {e}"))?;
    Ok(rows
        .iter()
        .map(|row| (row.get("id"), row.get::<i64, _>("os_alarm_id") as i32))
        .collect())
}

async fn load_assigned_alarm_ids(pool: &SqlitePool) -> Result<HashSet<i32>, String> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT os_alarm_id FROM schedule_occurrences
         WHERE status = 'pending' AND os_alarm_id IS NOT NULL",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to load assigned OS alarm ids: {e}"))?;
    Ok(ids.into_iter().map(|id| id as i32).collect())
}

async fn set_alarm_marker(
    pool: &SqlitePool,
    occurrence_id: &str,
    alarm_id: Option<i32>,
) -> Result<(), String> {
    sqlx::query("UPDATE schedule_occurrences SET os_alarm_id = $1 WHERE id = $2")
        .bind(alarm_id)
        .bind(occurrence_id)
        .execute(pool)
        .await
        .map_err(|e| format!("Failed to record OS alarm: {e}"))?;
    Ok(())
}

async fn clear_stale_markers(pool: &SqlitePool, keep: &HashSet<String>) -> Result<(), String> {
    let marked: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM schedule_occurrences
         WHERE status = 'pending' AND os_alarm_id IS NOT NULL",
    )
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to load OS alarm markers: {e}"))?;
    for occurrence_id in marked.iter().filter(|id| !keep.contains(*id)) {
        set_alarm_marker(pool, occurrence_id, None).await?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod testing {
    use std::collections::BTreeMap;
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    pub struct FakeAlarms {
        pub installed: Mutex<BTreeMap<i32, OsAlarm>>,
        pub exact: Mutex<bool>,
        pub exact_requests: Mutex<usize>,
        pub fail_schedule: Mutex<bool>,
        pub schedule_calls: Mutex<usize>,
    }

    impl FakeAlarms {
        pub fn fire(&self, id: i32) {
            self.installed.lock().unwrap().remove(&id);
        }

        pub fn lose_all(&self) {
            self.installed.lock().unwrap().clear();
        }

        pub fn alarms(&self) -> Vec<OsAlarm> {
            self.installed.lock().unwrap().values().cloned().collect()
        }
    }

    impl AlarmBackend for std::sync::Arc<FakeAlarms> {
        fn schedule(&self, alarm: &OsAlarm) -> Result<(), String> {
            *self.schedule_calls.lock().unwrap() += 1;
            if *self.fail_schedule.lock().unwrap() {
                return Err("refused".to_string());
            }
            self.installed
                .lock()
                .unwrap()
                .insert(alarm.id, alarm.clone());
            Ok(())
        }

        fn cancel(&self, ids: &[i32]) -> Result<(), String> {
            let mut installed = self.installed.lock().unwrap();
            for id in ids {
                installed.remove(id);
            }
            Ok(())
        }

        fn pending(&self) -> Result<Vec<OsAlarm>, String> {
            Ok(self.alarms())
        }

        fn exact_alarms_allowed(&self) -> bool {
            *self.exact.lock().unwrap()
        }

        fn request_exact_alarms(&self) -> Result<(), String> {
            *self.exact_requests.lock().unwrap() += 1;
            Ok(())
        }
    }

    pub fn os_alarms(fake: &std::sync::Arc<FakeAlarms>) -> OsAlarms {
        OsAlarms::new(Box::new(fake.clone()))
    }

    pub async fn add_reminder(
        pool: &SqlitePool,
        memory_id: &str,
        occurrence_id: &str,
        fire_at: i64,
    ) {
        let schedule_id = format!("schedule-{occurrence_id}");
        sqlx::query(
            "INSERT INTO memory_schedules (id, memory_id, kind, mode, once_at, channel)
             VALUES ($1, $2, 'reminder', 'once', $3, 'reminders')",
        )
        .bind(&schedule_id)
        .bind(memory_id)
        .bind(fire_at)
        .execute(pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO schedule_occurrences (id, schedule_id, memory_id, kind, fire_at)
             VALUES ($1, $2, $3, 'reminder', $4)",
        )
        .bind(occurrence_id)
        .bind(&schedule_id)
        .bind(memory_id)
        .bind(fire_at)
        .execute(pool)
        .await
        .unwrap();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::testing::{add_reminder, os_alarms, FakeAlarms};
    use super::*;
    use crate::testing::{insert_memory, migrated_pool, soft_delete};

    const NOW: i64 = 1_800_000_000_000;
    const MINUTE: i64 = 60_000;

    async fn marker(pool: &SqlitePool, occurrence_id: &str) -> Option<i64> {
        sqlx::query_scalar("SELECT os_alarm_id FROM schedule_occurrences WHERE id = $1")
            .bind(occurrence_id)
            .fetch_one(pool)
            .await
            .unwrap()
    }

    struct Fixture {
        _dir: tempfile::TempDir,
        pool: SqlitePool,
        fake: Arc<FakeAlarms>,
        alarms: OsAlarms,
    }

    async fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let pool = migrated_pool(&dir.path().join("memories.db")).await;
        let fake = Arc::new(FakeAlarms::default());
        let alarms = os_alarms(&fake);
        Fixture {
            _dir: dir,
            pool,
            fake,
            alarms,
        }
    }

    #[tokio::test]
    async fn schedules_an_upcoming_reminder_with_the_memory_title() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Pay rent"), Some("flat 4")).await;
        add_reminder(&f.pool, "m1", "o1", NOW + 5 * MINUTE).await;

        let report = f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();

        assert_eq!(report.scheduled, 1);
        let alarms = f.fake.alarms();
        assert_eq!(alarms.len(), 1);
        assert_eq!(alarms[0].title, "Pay rent");
        assert_eq!(alarms[0].fire_at, NOW + 5 * MINUTE);
        assert_eq!(alarms[0].channel, "reminders");
        assert_eq!(marker(&f.pool, "o1").await, Some(alarms[0].id as i64));
    }

    async fn add_picture(pool: &SqlitePool, memory_id: &str, thumb_relpath: &str) {
        sqlx::query("UPDATE memories SET type = 'image' WHERE id = $1")
            .bind(memory_id)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO attachments (id, content_hash, mime_type, byte_size, storage_relpath)
             VALUES ('a1', 'hash-a1', 'image/jpeg', 10, 'originals/a1')",
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query("INSERT INTO memory_attachments (memory_id, attachment_id, position) VALUES ($1, 'a1', 0)")
            .bind(memory_id)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO attachment_thumbs (attachment_id, mime_type, byte_size, storage_relpath)
             VALUES ('a1', 'image/webp', 10, $1)",
        )
        .bind(thumb_relpath)
        .execute(pool)
        .await
        .unwrap();
    }

    async fn use_content_mode(pool: &SqlitePool, content_mode: &str) {
        sqlx::query("UPDATE memory_schedules SET content_mode = $1")
            .bind(content_mode)
            .execute(pool)
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn hands_the_thumbnail_of_a_picture_reminder_to_the_alarm() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Above the clouds"), None).await;
        add_picture(&f.pool, "m1", "thumbs/aa/a1_thumb.webp").await;
        add_reminder(&f.pool, "m1", "o1", NOW + 5 * MINUTE).await;
        use_content_mode(&f.pool, "media_thumbnail").await;

        f.alarms
            .reconcile(&f.pool, Some(Path::new("/data/attachments")), NOW)
            .await
            .unwrap();

        let alarms = f.fake.alarms();
        assert_eq!(alarms[0].title, "Above the clouds");
        assert_eq!(
            alarms[0].thumbnail.as_deref(),
            Some("/data/attachments/thumbs/aa/a1_thumb.webp")
        );
    }

    #[tokio::test]
    async fn an_automatic_picture_reminder_carries_the_thumbnail_too() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Above the clouds"), None).await;
        add_picture(&f.pool, "m1", "thumbs/aa/a1_thumb.webp").await;
        add_reminder(&f.pool, "m1", "o1", NOW + 5 * MINUTE).await;

        f.alarms
            .reconcile(&f.pool, Some(Path::new("/data/attachments")), NOW)
            .await
            .unwrap();

        assert_eq!(
            f.fake.alarms()[0].thumbnail.as_deref(),
            Some("/data/attachments/thumbs/aa/a1_thumb.webp")
        );
    }

    #[tokio::test]
    async fn a_note_reminder_has_no_thumbnail() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Pay rent"), None).await;
        add_reminder(&f.pool, "m1", "o1", NOW + 5 * MINUTE).await;

        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();

        assert_eq!(f.fake.alarms()[0].thumbnail, None);
    }

    #[tokio::test]
    async fn leaves_an_unchanged_alarm_alone_after_the_first_pass() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Pay rent"), None).await;
        add_reminder(&f.pool, "m1", "o1", NOW + 5 * MINUTE).await;

        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();
        let again = f
            .alarms
            .reconcile(&f.pool, None, NOW + 1_000)
            .await
            .unwrap();

        assert_eq!(again, ReconcileReport::default());
        assert_eq!(*f.fake.schedule_calls.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn reschedules_when_the_time_moves() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Pay rent"), None).await;
        add_reminder(&f.pool, "m1", "o1", NOW + 5 * MINUTE).await;
        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();
        let first_id = f.fake.alarms()[0].id;

        sqlx::query("UPDATE schedule_occurrences SET fire_at = $1 WHERE id = 'o1'")
            .bind(NOW + 20 * MINUTE)
            .execute(&f.pool)
            .await
            .unwrap();
        let report = f
            .alarms
            .reconcile(&f.pool, None, NOW + 1_000)
            .await
            .unwrap();

        assert_eq!(report.scheduled, 1);
        let alarms = f.fake.alarms();
        assert_eq!(alarms.len(), 1);
        assert_eq!(alarms[0].id, first_id);
        assert_eq!(alarms[0].fire_at, NOW + 20 * MINUTE);
    }

    #[tokio::test]
    async fn reschedules_when_the_title_changes() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Pay rent"), None).await;
        add_reminder(&f.pool, "m1", "o1", NOW + 5 * MINUTE).await;
        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();

        sqlx::query("UPDATE memories SET title = 'Pay rent today' WHERE id = 'm1'")
            .execute(&f.pool)
            .await
            .unwrap();
        f.alarms
            .reconcile(&f.pool, None, NOW + 1_000)
            .await
            .unwrap();

        assert_eq!(f.fake.alarms()[0].title, "Pay rent today");
    }

    #[tokio::test]
    async fn cancels_when_the_occurrence_is_cancelled_or_deleted() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Pay rent"), None).await;
        insert_memory(&f.pool, "m2", Some("Call mom"), None).await;
        add_reminder(&f.pool, "m1", "o1", NOW + 5 * MINUTE).await;
        add_reminder(&f.pool, "m2", "o2", NOW + 6 * MINUTE).await;
        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();
        assert_eq!(f.fake.alarms().len(), 2);

        sqlx::query("UPDATE schedule_occurrences SET status = 'cancelled' WHERE id = 'o1'")
            .execute(&f.pool)
            .await
            .unwrap();
        sqlx::query("DELETE FROM memory_schedules WHERE id = 'schedule-o2'")
            .execute(&f.pool)
            .await
            .unwrap();
        let report = f
            .alarms
            .reconcile(&f.pool, None, NOW + 1_000)
            .await
            .unwrap();

        assert_eq!(report.cancelled, 2);
        assert!(f.fake.alarms().is_empty());
    }

    #[tokio::test]
    async fn cancels_when_the_memory_goes_to_trash_and_restores_when_it_returns() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Pay rent"), None).await;
        add_reminder(&f.pool, "m1", "o1", NOW + 5 * MINUTE).await;
        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();

        soft_delete(&f.pool, "m1").await;
        f.alarms
            .reconcile(&f.pool, None, NOW + 1_000)
            .await
            .unwrap();
        assert!(f.fake.alarms().is_empty());
        assert_eq!(marker(&f.pool, "o1").await, None);

        sqlx::query("UPDATE memories SET deleted_at = NULL WHERE id = 'm1'")
            .execute(&f.pool)
            .await
            .unwrap();
        f.alarms
            .reconcile(&f.pool, None, NOW + 2_000)
            .await
            .unwrap();
        assert_eq!(f.fake.alarms().len(), 1);
    }

    #[tokio::test]
    async fn rewrites_an_alarm_whose_stored_payload_became_unreadable() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Pay rent"), None).await;
        add_reminder(&f.pool, "m1", "o1", NOW + 5 * MINUTE).await;
        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();
        let id = f.fake.alarms()[0].id;
        f.fake.installed.lock().unwrap().insert(
            id,
            OsAlarm {
                id,
                fire_at: 0,
                memory_id: None,
                title: String::new(),
                body: String::new(),
                channel: String::new(),
                thumbnail: None,
            },
        );

        f.alarms
            .reconcile(&f.pool, None, NOW + 1_000)
            .await
            .unwrap();

        let alarms = f.fake.alarms();
        assert_eq!(alarms.len(), 1);
        assert_eq!(alarms[0].title, "Pay rent");
        assert_eq!(alarms[0].fire_at, NOW + 5 * MINUTE);
    }

    #[tokio::test]
    async fn cancels_orphaned_alarms_that_no_occurrence_owns() {
        let f = fixture().await;
        f.fake.installed.lock().unwrap().insert(
            777,
            OsAlarm {
                id: 777,
                fire_at: NOW + MINUTE,
                memory_id: None,
                title: "ghost".to_string(),
                body: String::new(),
                channel: "reminders".to_string(),
                thumbnail: None,
            },
        );

        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();

        assert!(f.fake.alarms().is_empty());
    }

    #[tokio::test]
    async fn keeps_the_alarm_of_a_due_reminder_until_the_engine_settles_it() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Pay rent"), None).await;
        add_reminder(&f.pool, "m1", "o1", NOW + 5 * MINUTE).await;
        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();

        let report = f
            .alarms
            .reconcile(&f.pool, None, NOW + 5 * MINUTE + 1_000)
            .await
            .unwrap();

        assert_eq!(report.cancelled, 0);
        assert_eq!(f.fake.alarms().len(), 1);
        assert!(marker(&f.pool, "o1").await.is_some());
    }

    #[tokio::test]
    async fn schedules_only_the_soonest_alarms() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Water plants"), None).await;
        for index in 0..(MAX_OS_ALARMS + 6) {
            add_reminder(
                &f.pool,
                "m1",
                &format!("o{index}"),
                NOW + (index + 10) * MINUTE,
            )
            .await;
        }

        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();

        let alarms = f.fake.alarms();
        assert_eq!(alarms.len() as i64, MAX_OS_ALARMS);
        assert!(alarms
            .iter()
            .all(|a| a.fire_at < NOW + (MAX_OS_ALARMS + 10) * MINUTE));
        assert_eq!(
            marker(&f.pool, &format!("o{}", MAX_OS_ALARMS + 1)).await,
            None
        );
    }

    #[tokio::test]
    async fn rolls_the_window_forward_as_alarms_fire() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Water plants"), None).await;
        for index in 0..(MAX_OS_ALARMS + 36) {
            add_reminder(
                &f.pool,
                "m1",
                &format!("o{index}"),
                NOW + (index + 10) * MINUTE,
            )
            .await;
        }
        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();

        sqlx::query("UPDATE schedule_occurrences SET status = 'fired' WHERE fire_at <= $1")
            .bind(NOW + 20 * MINUTE)
            .execute(&f.pool)
            .await
            .unwrap();
        f.alarms
            .reconcile(&f.pool, None, NOW + 20 * MINUTE)
            .await
            .unwrap();

        let alarms = f.fake.alarms();
        assert_eq!(alarms.len() as i64, MAX_OS_ALARMS);
        assert!(alarms.iter().all(|a| a.fire_at > NOW + 20 * MINUTE));
    }

    #[tokio::test]
    async fn a_refused_schedule_leaves_no_marker_so_the_engine_still_notifies() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Pay rent"), None).await;
        add_reminder(&f.pool, "m1", "o1", NOW + 5 * MINUTE).await;
        *f.fake.fail_schedule.lock().unwrap() = true;

        let report = f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();

        assert_eq!(report.scheduled, 0);
        assert_eq!(marker(&f.pool, "o1").await, None);
    }

    #[tokio::test]
    async fn skips_reminders_too_close_to_hand_to_the_os() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Pay rent"), None).await;
        add_reminder(&f.pool, "m1", "o1", NOW + 2_000).await;

        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();

        assert!(f.fake.alarms().is_empty());
        assert_eq!(marker(&f.pool, "o1").await, None);
    }

    #[tokio::test]
    async fn hands_every_alarm_over_again_when_exact_access_changes() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Pay rent"), None).await;
        add_reminder(&f.pool, "m1", "o1", NOW + 5 * MINUTE).await;
        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();
        f.alarms
            .reconcile(&f.pool, None, NOW + 1_000)
            .await
            .unwrap();
        assert_eq!(*f.fake.schedule_calls.lock().unwrap(), 1);

        *f.fake.exact.lock().unwrap() = true;
        f.alarms
            .reconcile(&f.pool, None, NOW + 2_000)
            .await
            .unwrap();

        assert_eq!(*f.fake.schedule_calls.lock().unwrap(), 2);
    }

    #[tokio::test]
    async fn a_new_process_hands_every_alarm_over_again() {
        let f = fixture().await;
        insert_memory(&f.pool, "m1", Some("Pay rent"), None).await;
        add_reminder(&f.pool, "m1", "o1", NOW + 5 * MINUTE).await;
        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();

        let relaunched = os_alarms(&f.fake);
        relaunched
            .reconcile(&f.pool, None, NOW + 1_000)
            .await
            .unwrap();

        assert_eq!(*f.fake.schedule_calls.lock().unwrap(), 2);
        assert_eq!(f.fake.alarms().len(), 1);
    }

    #[tokio::test]
    async fn asks_for_exact_access_only_while_it_is_denied() {
        let f = fixture().await;

        f.alarms.request_exact_alarms_if_denied();
        *f.fake.exact.lock().unwrap() = true;
        f.alarms.request_exact_alarms_if_denied();

        assert_eq!(*f.fake.exact_requests.lock().unwrap(), 1);
    }

    #[test]
    fn alarm_ids_are_positive_stable_and_collision_free() {
        let mut taken = HashSet::new();
        let first = allocate_alarm_id("occurrence", &mut taken);
        let second = allocate_alarm_id("occurrence", &mut taken);

        assert!(first > 0);
        assert_eq!(first, stable_alarm_id("occurrence"));
        assert_ne!(first, second);
        assert!(second > 0);
    }
}
