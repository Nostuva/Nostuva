use std::collections::HashSet;
use std::path::Path;

use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqlitePool};

use crate::scheduler::engine::{bump_attempt, mark_occurrence_status};
use crate::scheduler::notifications::{
    build_content, channel_for_reminder, NotificationSink, OutgoingNotification, CHANNEL_REMINDERS,
};
use crate::scheduler::os_alarms::{OsAlarms, OS_ALARM_GRACE_MS};

const SUMMARY_TITLE_LIMIT: usize = 4;

pub struct DueReminder {
    pub occurrence_id: String,
    pub memory_id: String,
    pub fire_at: i64,
    pub os_alarm_id: Option<i64>,
    pub content_mode: String,
    pub custom_title: Option<String>,
    pub custom_body: Option<String>,
    pub channel: String,
}

impl DueReminder {
    pub fn from_row(row: &SqliteRow) -> Self {
        let schedule_kind: String = row.get("schedule_kind");
        let channel: String = row.get("channel");
        Self {
            occurrence_id: row.get("id"),
            memory_id: row.get("memory_id"),
            fire_at: row.get("fire_at"),
            os_alarm_id: row.get("os_alarm_id"),
            content_mode: row.get("content_mode"),
            custom_title: row.get("custom_title"),
            custom_body: row.get("custom_body"),
            channel: channel_for_reminder(&schedule_kind, &channel),
        }
    }
}

pub enum AlarmView {
    Absent,
    Unknown,
    Installed(HashSet<i32>),
}

impl AlarmView {
    pub fn of(alarms: Option<&OsAlarms>) -> Self {
        let Some(alarms) = alarms else {
            return Self::Absent;
        };
        match alarms.installed_ids() {
            Ok(ids) => Self::Installed(ids),
            Err(e) => {
                log::warn!("Could not read the OS alarms: {e}");
                Self::Unknown
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Delivery {
    Notify { cancel_alarm: Option<i32> },
    AlreadyDelivered,
    Wait,
}

pub fn classify(reminder: &DueReminder, now_ms: i64, view: &AlarmView) -> Delivery {
    let Some(alarm_id) = reminder.os_alarm_id else {
        return Delivery::Notify { cancel_alarm: None };
    };
    match view {
        AlarmView::Absent => Delivery::Notify { cancel_alarm: None },
        AlarmView::Unknown => Delivery::Wait,
        AlarmView::Installed(ids) if !ids.contains(&(alarm_id as i32)) => {
            Delivery::AlreadyDelivered
        }
        AlarmView::Installed(_) if now_ms - reminder.fire_at >= OS_ALARM_GRACE_MS => {
            Delivery::Notify {
                cancel_alarm: Some(alarm_id as i32),
            }
        }
        AlarmView::Installed(_) => Delivery::Wait,
    }
}

pub fn summarise_missed(titles: &[String]) -> (String, String) {
    let mut distinct: Vec<(&str, usize)> = Vec::new();
    for title in titles {
        match distinct
            .iter_mut()
            .find(|(seen, _)| *seen == title.as_str())
        {
            Some((_, count)) => *count += 1,
            None => distinct.push((title.as_str(), 1)),
        }
    }

    let mut parts: Vec<String> = distinct
        .iter()
        .take(SUMMARY_TITLE_LIMIT)
        .map(|(title, count)| {
            if *count > 1 {
                format!("{title} ×{count}")
            } else {
                (*title).to_string()
            }
        })
        .collect();
    if distinct.len() > SUMMARY_TITLE_LIMIT {
        parts.push(format!("+{} more", distinct.len() - SUMMARY_TITLE_LIMIT));
    }

    (
        format!(
            "{} reminders came due while Nostuva was closed",
            titles.len()
        ),
        parts.join(", "),
    )
}

pub struct Deliverer<'a> {
    pub pool: &'a SqlitePool,
    pub sink: &'a dyn NotificationSink,
    pub alarms: Option<&'a OsAlarms>,
    pub attachments_dir: Option<&'a Path>,
}

struct Ready {
    reminder: DueReminder,
    cancel_alarm: Option<i32>,
}

impl Deliverer<'_> {
    pub async fn deliver_each(
        &self,
        reminders: Vec<DueReminder>,
        now_ms: i64,
    ) -> Result<(), String> {
        let ready = self.settle(reminders, now_ms).await?;
        for item in ready {
            self.deliver_one(item).await?;
        }
        Ok(())
    }

    pub async fn deliver_launch_batch(
        &self,
        reminders: Vec<DueReminder>,
        now_ms: i64,
    ) -> Result<(), String> {
        let mut ready = self.settle(reminders, now_ms).await?;
        if ready.len() < 2 {
            for item in ready {
                self.deliver_one(item).await?;
            }
            return Ok(());
        }

        let mut titles = Vec::new();
        let mut summarised = Vec::new();
        for item in ready.drain(..) {
            match self.title_of(&item.reminder).await {
                Ok(title) => {
                    titles.push(title);
                    summarised.push(item);
                }
                Err(e) => {
                    log::warn!("Reminder notification failed: {e}");
                    bump_attempt(self.pool, &item.reminder.occurrence_id, &e).await?;
                }
            }
        }
        if summarised.is_empty() {
            return Ok(());
        }

        log::info!(
            "Missed reminder summary shown for {} occurrence(s)",
            summarised.len()
        );
        let (title, body) = summarise_missed(&titles);
        self.cancel_alarms(summarised.iter().filter_map(|item| item.cancel_alarm));
        let shown = self.sink.show(&OutgoingNotification {
            memory_id: None,
            channel: CHANNEL_REMINDERS.to_string(),
            title,
            body,
            icon: None,
        });
        for item in summarised {
            match &shown {
                Ok(()) => {
                    mark_occurrence_status(self.pool, &item.reminder.occurrence_id, "fired", None)
                        .await?
                }
                Err(e) => bump_attempt(self.pool, &item.reminder.occurrence_id, e).await?,
            }
        }
        if let Err(e) = shown {
            log::warn!("Missed reminder summary failed: {e}");
        }
        Ok(())
    }

    async fn settle(&self, reminders: Vec<DueReminder>, now_ms: i64) -> Result<Vec<Ready>, String> {
        let view = AlarmView::of(self.alarms);
        let mut ready = Vec::new();
        for reminder in reminders {
            match classify(&reminder, now_ms, &view) {
                Delivery::Wait => {}
                Delivery::AlreadyDelivered => {
                    mark_occurrence_status(self.pool, &reminder.occurrence_id, "fired", None)
                        .await?;
                }
                Delivery::Notify { cancel_alarm } => ready.push(Ready {
                    reminder,
                    cancel_alarm,
                }),
            }
        }
        Ok(ready)
    }

    async fn title_of(&self, reminder: &DueReminder) -> Result<String, String> {
        Ok(self.content_of(reminder).await?.title)
    }

    async fn content_of(
        &self,
        reminder: &DueReminder,
    ) -> Result<crate::scheduler::notifications::NotificationContent, String> {
        build_content(
            self.pool,
            self.attachments_dir,
            &reminder.memory_id,
            &reminder.content_mode,
            reminder.custom_title.as_deref(),
            reminder.custom_body.as_deref(),
        )
        .await
    }

    fn cancel_alarms(&self, ids: impl Iterator<Item = i32>) {
        let ids: Vec<i32> = ids.collect();
        if ids.is_empty() {
            return;
        }
        if let Some(alarms) = self.alarms {
            if let Err(e) = alarms.cancel(&ids) {
                log::warn!("Could not cancel OS alarms before notifying: {e}");
            }
        }
    }

    async fn deliver_one(&self, item: Ready) -> Result<(), String> {
        let reminder = &item.reminder;
        let shown = match self.content_of(reminder).await {
            Ok(content) => {
                self.cancel_alarms(item.cancel_alarm.into_iter());
                self.sink.show(&OutgoingNotification {
                    memory_id: Some(reminder.memory_id.clone()),
                    channel: reminder.channel.clone(),
                    title: content.title,
                    body: content.body,
                    icon: content.attachment_path,
                })
            }
            Err(e) => Err(e),
        };
        match shown {
            Ok(()) => {
                log::info!(
                    "Reminder shown: occurrence {} of memory {} was due at {}",
                    reminder.occurrence_id,
                    reminder.memory_id,
                    reminder.fire_at
                );
                mark_occurrence_status(self.pool, &reminder.occurrence_id, "fired", None).await
            }
            Err(e) => {
                log::warn!("Reminder notification failed: {e}");
                bump_attempt(self.pool, &reminder.occurrence_id, &e).await
            }
        }
    }
}

pub async fn load_due_reminders(
    pool: &SqlitePool,
    now_ms: i64,
) -> Result<Vec<DueReminder>, String> {
    let rows = sqlx::query(
        r#"SELECT o.id, o.memory_id, o.fire_at, o.os_alarm_id,
                  s.content_mode, s.custom_title, s.custom_body, s.channel,
                  s.kind AS schedule_kind
           FROM schedule_occurrences o
           JOIN memory_schedules s ON s.id = o.schedule_id
           JOIN memories m ON m.id = o.memory_id
           WHERE o.kind = 'reminder' AND o.status = 'pending' AND o.fire_at <= $1
             AND s.enabled = 1 AND m.deleted_at IS NULL
           ORDER BY o.fire_at ASC"#,
    )
    .bind(now_ms)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("Failed to load due reminders: {e}"))?;
    Ok(rows.iter().map(DueReminder::from_row).collect())
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::scheduler::os_alarms::testing::{os_alarms, FakeAlarms};
    use crate::testing::{insert_memory, migrated_pool};

    const NOW: i64 = 1_800_000_000_000;
    const MINUTE: i64 = 60_000;

    #[derive(Default)]
    struct RecordingSink {
        shown: Mutex<Vec<(String, String, String)>>,
        fail: Mutex<bool>,
    }

    impl RecordingSink {
        fn titles(&self) -> Vec<String> {
            self.shown
                .lock()
                .unwrap()
                .iter()
                .map(|(_, title, _)| title.clone())
                .collect()
        }

        fn count(&self) -> usize {
            self.shown.lock().unwrap().len()
        }
    }

    impl NotificationSink for RecordingSink {
        fn show(&self, n: &OutgoingNotification) -> Result<(), String> {
            if *self.fail.lock().unwrap() {
                return Err("no notification server".to_string());
            }
            self.shown
                .lock()
                .unwrap()
                .push((n.channel.clone(), n.title.clone(), n.body.clone()));
            Ok(())
        }
    }

    struct Fixture {
        _dir: tempfile::TempDir,
        pool: SqlitePool,
        sink: RecordingSink,
        fake: Arc<FakeAlarms>,
        alarms: OsAlarms,
    }

    impl Fixture {
        async fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let pool = migrated_pool(&dir.path().join("memories.db")).await;
            let fake = Arc::new(FakeAlarms::default());
            let alarms = os_alarms(&fake);
            Self {
                _dir: dir,
                pool,
                sink: RecordingSink::default(),
                fake,
                alarms,
            }
        }

        fn deliverer(&self, with_alarms: bool) -> Deliverer<'_> {
            Deliverer {
                pool: &self.pool,
                sink: &self.sink,
                alarms: with_alarms.then_some(&self.alarms),
                attachments_dir: None,
            }
        }

        async fn remind(&self, memory_title: &str, occurrence_id: &str, fire_at: i64) {
            let memory_id = format!("memory-{occurrence_id}");
            insert_memory(&self.pool, &memory_id, Some(memory_title), None).await;
            let schedule_id = format!("schedule-{occurrence_id}");
            sqlx::query(
                "INSERT INTO memory_schedules (id, memory_id, kind, mode, once_at, channel)
                 VALUES ($1, $2, 'reminder', 'once', $3, 'reminders')",
            )
            .bind(&schedule_id)
            .bind(&memory_id)
            .bind(fire_at)
            .execute(&self.pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO schedule_occurrences (id, schedule_id, memory_id, kind, fire_at)
                 VALUES ($1, $2, $3, 'reminder', $4)",
            )
            .bind(occurrence_id)
            .bind(&schedule_id)
            .bind(&memory_id)
            .bind(fire_at)
            .execute(&self.pool)
            .await
            .unwrap();
        }

        async fn status(&self, occurrence_id: &str) -> String {
            sqlx::query_scalar("SELECT status FROM schedule_occurrences WHERE id = $1")
                .bind(occurrence_id)
                .fetch_one(&self.pool)
                .await
                .unwrap()
        }

        async fn attempts(&self, occurrence_id: &str) -> i64 {
            sqlx::query_scalar("SELECT attempts FROM schedule_occurrences WHERE id = $1")
                .bind(occurrence_id)
                .fetch_one(&self.pool)
                .await
                .unwrap()
        }

        async fn due(&self, now_ms: i64) -> Vec<DueReminder> {
            load_due_reminders(&self.pool, now_ms).await.unwrap()
        }
    }

    #[tokio::test]
    async fn without_an_os_alarm_the_engine_notifies_once() {
        let f = Fixture::new().await;
        f.remind("Pay rent", "o1", NOW - MINUTE).await;

        f.deliverer(false)
            .deliver_each(f.due(NOW).await, NOW)
            .await
            .unwrap();
        f.deliverer(false)
            .deliver_each(f.due(NOW + 1).await, NOW + 1)
            .await
            .unwrap();

        assert_eq!(f.sink.titles(), ["Pay rent"]);
        assert_eq!(f.status("o1").await, "fired");
    }

    #[tokio::test]
    async fn an_alarm_the_os_already_fired_is_settled_without_a_second_notification() {
        let f = Fixture::new().await;
        f.remind("Pay rent", "o1", NOW + 5 * MINUTE).await;
        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();
        let alarm_id = f.fake.alarms()[0].id;
        f.fake.fire(alarm_id);
        let later = NOW + 5 * MINUTE + 10_000;

        f.deliverer(true)
            .deliver_each(f.due(later).await, later)
            .await
            .unwrap();

        assert_eq!(f.sink.count(), 0);
        assert_eq!(f.status("o1").await, "fired");
    }

    #[tokio::test]
    async fn the_engine_leaves_a_fresh_due_reminder_to_the_os_alarm() {
        let f = Fixture::new().await;
        f.remind("Pay rent", "o1", NOW + 5 * MINUTE).await;
        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();
        let just_due = NOW + 5 * MINUTE + 10_000;

        f.deliverer(true)
            .deliver_each(f.due(just_due).await, just_due)
            .await
            .unwrap();

        assert_eq!(f.sink.count(), 0);
        assert_eq!(f.status("o1").await, "pending");
        assert_eq!(f.fake.alarms().len(), 1);
    }

    #[tokio::test]
    async fn a_lost_alarm_is_cancelled_and_notified_once_after_the_grace_period() {
        let f = Fixture::new().await;
        f.remind("Pay rent", "o1", NOW + 5 * MINUTE).await;
        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();
        let overdue = NOW + 5 * MINUTE + OS_ALARM_GRACE_MS;

        f.deliverer(true)
            .deliver_each(f.due(overdue).await, overdue)
            .await
            .unwrap();
        f.deliverer(true)
            .deliver_each(f.due(overdue + 30_000).await, overdue + 30_000)
            .await
            .unwrap();

        assert_eq!(f.sink.titles(), ["Pay rent"]);
        assert!(f.fake.alarms().is_empty());
        assert_eq!(f.status("o1").await, "fired");
    }

    #[tokio::test]
    async fn an_unreadable_alarm_list_never_causes_a_duplicate() {
        let reminder = DueReminder {
            occurrence_id: "o1".to_string(),
            memory_id: "m1".to_string(),
            fire_at: NOW,
            os_alarm_id: Some(5),
            content_mode: "auto".to_string(),
            custom_title: None,
            custom_body: None,
            channel: "reminders".to_string(),
        };

        assert_eq!(
            classify(&reminder, NOW + 10 * MINUTE, &AlarmView::Unknown),
            Delivery::Wait
        );
    }

    #[tokio::test]
    async fn a_reminder_without_a_marker_is_notified_even_when_alarms_exist() {
        let f = Fixture::new().await;
        f.remind("Pay rent", "o1", NOW + 2_000).await;
        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();
        let later = NOW + 10_000;

        f.deliverer(true)
            .deliver_each(f.due(later).await, later)
            .await
            .unwrap();

        assert_eq!(f.sink.titles(), ["Pay rent"]);
    }

    #[tokio::test]
    async fn a_failed_notification_stays_pending_and_counts_an_attempt() {
        let f = Fixture::new().await;
        f.remind("Pay rent", "o1", NOW - MINUTE).await;
        *f.sink.fail.lock().unwrap() = true;

        f.deliverer(false)
            .deliver_each(f.due(NOW).await, NOW)
            .await
            .unwrap();

        assert_eq!(f.status("o1").await, "pending");
        assert_eq!(f.attempts("o1").await, 1);
    }

    #[tokio::test]
    async fn launch_shows_a_single_missed_reminder_as_itself() {
        let f = Fixture::new().await;
        f.remind("Pay rent", "o1", NOW - 3 * 60 * MINUTE).await;

        f.deliverer(false)
            .deliver_launch_batch(f.due(NOW).await, NOW)
            .await
            .unwrap();

        assert_eq!(f.sink.titles(), ["Pay rent"]);
        assert_eq!(f.status("o1").await, "fired");
    }

    #[tokio::test]
    async fn launch_summarises_several_missed_reminders_in_one_notification() {
        let f = Fixture::new().await;
        f.remind("Pay rent", "o1", NOW - 3 * 60 * MINUTE).await;
        f.remind("Call mom", "o2", NOW - 2 * 60 * MINUTE).await;
        f.remind("Take pills", "o3", NOW - 60 * MINUTE).await;

        f.deliverer(false)
            .deliver_launch_batch(f.due(NOW).await, NOW)
            .await
            .unwrap();

        let shown = f.sink.shown.lock().unwrap().clone();
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].1, "3 reminders came due while Nostuva was closed");
        assert_eq!(shown[0].2, "Pay rent, Call mom, Take pills");
        for id in ["o1", "o2", "o3"] {
            assert_eq!(f.status(id).await, "fired");
        }
    }

    #[tokio::test]
    async fn missed_reminders_are_shown_once_across_launches() {
        let f = Fixture::new().await;
        f.remind("Pay rent", "o1", NOW - 3 * 60 * MINUTE).await;
        f.remind("Call mom", "o2", NOW - 2 * 60 * MINUTE).await;

        f.deliverer(false)
            .deliver_launch_batch(f.due(NOW).await, NOW)
            .await
            .unwrap();
        f.deliverer(false)
            .deliver_launch_batch(f.due(NOW + 5 * MINUTE).await, NOW + 5 * MINUTE)
            .await
            .unwrap();
        f.deliverer(false)
            .deliver_each(f.due(NOW + 6 * MINUTE).await, NOW + 6 * MINUTE)
            .await
            .unwrap();

        assert_eq!(f.sink.count(), 1);
    }

    #[tokio::test]
    async fn a_failed_summary_leaves_the_reminders_for_the_next_cycle() {
        let f = Fixture::new().await;
        f.remind("Pay rent", "o1", NOW - 3 * 60 * MINUTE).await;
        f.remind("Call mom", "o2", NOW - 2 * 60 * MINUTE).await;
        *f.sink.fail.lock().unwrap() = true;

        f.deliverer(false)
            .deliver_launch_batch(f.due(NOW).await, NOW)
            .await
            .unwrap();
        assert_eq!(f.status("o1").await, "pending");

        *f.sink.fail.lock().unwrap() = false;
        f.deliverer(false)
            .deliver_each(f.due(NOW + 1).await, NOW + 1)
            .await
            .unwrap();
        assert_eq!(f.sink.titles(), ["Pay rent", "Call mom"]);
    }

    #[tokio::test]
    async fn launch_after_force_stop_notifies_missed_alarms_and_drops_their_os_entries() {
        let f = Fixture::new().await;
        f.remind("Pay rent", "o1", NOW + 5 * MINUTE).await;
        f.remind("Call mom", "o2", NOW + 6 * MINUTE).await;
        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();
        let launch = NOW + 30 * MINUTE;

        f.deliverer(true)
            .deliver_launch_batch(f.due(launch).await, launch)
            .await
            .unwrap();

        assert_eq!(f.sink.count(), 1);
        assert!(f.fake.alarms().is_empty());
        assert_eq!(f.status("o1").await, "fired");
        assert_eq!(f.status("o2").await, "fired");
    }

    #[tokio::test]
    async fn launch_after_the_os_delivered_everything_stays_silent() {
        let f = Fixture::new().await;
        f.remind("Pay rent", "o1", NOW + 5 * MINUTE).await;
        f.remind("Call mom", "o2", NOW + 6 * MINUTE).await;
        f.alarms.reconcile(&f.pool, None, NOW).await.unwrap();
        f.fake.lose_all();
        let launch = NOW + 30 * MINUTE;

        f.deliverer(true)
            .deliver_launch_batch(f.due(launch).await, launch)
            .await
            .unwrap();

        assert_eq!(f.sink.count(), 0);
        assert_eq!(f.status("o1").await, "fired");
        assert_eq!(f.status("o2").await, "fired");
    }

    #[test]
    fn summary_groups_repeats_and_caps_the_list() {
        let titles: Vec<String> = [
            "Water plants",
            "Water plants",
            "Water plants",
            "Pay rent",
            "Call mom",
            "Take pills",
            "Stretch",
            "Read",
        ]
        .iter()
        .map(|t| (*t).to_string())
        .collect();

        let (title, body) = summarise_missed(&titles);

        assert_eq!(title, "8 reminders came due while Nostuva was closed");
        assert_eq!(
            body,
            "Water plants ×3, Pay rent, Call mom, Take pills, +2 more"
        );
    }
}
