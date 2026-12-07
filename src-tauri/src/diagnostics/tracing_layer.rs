use super::{recorder::Recorder, timestamp, LaunchHeader};
use log::{Log, Metadata, Record};
use std::fmt::Write;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::layer::{Context, Layer};

pub(super) struct LogBridge;

impl Log for LogBridge {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= log::Level::Info
            || metadata.target().starts_with("app_lib")
            || metadata.target().starts_with("webview")
            || metadata.target().starts_with("ort")
    }
    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let message = record.args();
        let target = record.target();
        macro_rules! forward {
            ($level:expr) => { tracing::event!(target: "nostuva_log", $level, legacy_message = %message, legacy_target = %target) };
        }
        match record.level() {
            log::Level::Error => forward!(tracing::Level::ERROR),
            log::Level::Warn => forward!(tracing::Level::WARN),
            log::Level::Info => forward!(tracing::Level::INFO),
            log::Level::Debug => forward!(tracing::Level::DEBUG),
            log::Level::Trace => forward!(tracing::Level::TRACE),
        }
    }
    fn flush(&self) {}
}

struct Fields {
    legacy: bool,
    message: String,
    target: String,
    numbers: String,
    failure: bool,
}

impl Visit for Fields {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        match (self.legacy, field.name()) {
            (true, "legacy_message") => {
                let _ = write!(self.message, "{value:?}");
            }
            (true, "legacy_target") => {
                let _ = write!(self.target, "{value:?}");
            }
            _ => {
                let _ = write!(self.numbers, " {}=[redacted]", field.name());
            }
        }
    }
    fn record_u64(&mut self, field: &Field, value: u64) {
        if field.name() == "operation" {
            let label = match value {
                0 => "dashboard_paint",
                1 => "search_results",
                2 => "memory_open",
                3 => "attachment_range",
                _ => "unknown",
            };
            let _ = write!(self.numbers, " operation={label}");
        } else {
            let _ = write!(self.numbers, " {}={value}", field.name());
        }
    }
    fn record_i64(&mut self, field: &Field, value: i64) {
        let _ = write!(self.numbers, " {}={value}", field.name());
    }
    fn record_f64(&mut self, field: &Field, value: f64) {
        let _ = write!(self.numbers, " {}={value}", field.name());
    }
    fn record_bool(&mut self, field: &Field, value: bool) {
        if field.name() == "budget_breach" && value {
            self.failure = true;
        }
        let _ = write!(self.numbers, " {}={value}", field.name());
    }
    fn record_str(&mut self, field: &Field, value: &str) {
        match (self.legacy, field.name()) {
            (true, "legacy_message") => self.message.push_str(value),
            (true, "legacy_target") => self.target.push_str(value),
            _ => {
                let _ = write!(self.numbers, " {}=[redacted]", field.name());
            }
        }
    }
}

pub(super) struct FlightLayer {
    pub inner: Box<dyn Log>,
    pub recorder: Arc<Mutex<Recorder>>,
    pub snapshot_lock: Arc<Mutex<()>>,
    pub header: LaunchHeader,
    pub home: String,
    pub started: Instant,
}

impl<S: Subscriber> Layer<S> for FlightLayer {
    fn enabled(&self, metadata: &tracing::Metadata<'_>, _: Context<'_, S>) -> bool {
        *metadata.level() <= tracing::Level::INFO
            || metadata.target().starts_with("app_lib")
            || metadata.target() == "nostuva_log"
            || metadata.target().starts_with("ort")
    }
    fn on_event(&self, event: &Event<'_>, _: Context<'_, S>) {
        let metadata = event.metadata();
        let mut fields = Fields {
            legacy: metadata.target() == "nostuva_log",
            message: String::new(),
            target: String::new(),
            numbers: String::new(),
            failure: *metadata.level() == tracing::Level::ERROR,
        };
        event.record(&mut fields);
        let target = if fields.legacy {
            fields.target.as_str()
        } else {
            metadata.target()
        };
        let message = if fields.legacy {
            fields.message.clone()
        } else {
            format!("{}{}", metadata.name(), fields.numbers)
        };
        let level = match *metadata.level() {
            tracing::Level::ERROR => log::Level::Error,
            tracing::Level::WARN => log::Level::Warn,
            tracing::Level::INFO => log::Level::Info,
            tracing::Level::DEBUG => log::Level::Debug,
            tracing::Level::TRACE => log::Level::Trace,
        };
        let line = super::logging::format_line(
            &timestamp(),
            level,
            target,
            &self.header,
            &message,
            &self.home,
        );
        let _guard = self
            .snapshot_lock
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Err(error) = self
            .recorder
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .record(&line, fields.failure, self.started.elapsed())
        {
            eprintln!("Nostuva flight recorder write failed: {}", error.kind());
        }
        if level <= log::Level::Info {
            self.inner.log(
                &Record::builder()
                    .level(level)
                    .target(target)
                    .args(format_args!("{message}"))
                    .build(),
            );
        }
    }
}
