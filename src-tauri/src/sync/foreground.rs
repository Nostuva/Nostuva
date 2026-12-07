use tauri::{AppHandle, Manager, RunEvent};
use tokio::sync::watch;

pub struct AppForeground {
    sender: watch::Sender<bool>,
}

impl AppForeground {
    pub fn new() -> Self {
        Self {
            sender: watch::Sender::new(true),
        }
    }

    pub fn set(&self, foreground: bool) {
        self.sender.send_replace(foreground);
    }

    pub fn subscribe(&self) -> watch::Receiver<bool> {
        self.sender.subscribe()
    }
}

impl Default for AppForeground {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(mobile)]
fn lifecycle_change(event: &RunEvent) -> Option<bool> {
    use tauri::WindowEvent::{Resumed, Suspended};
    match event {
        RunEvent::WindowEvent {
            event: Suspended, ..
        } => Some(false),
        RunEvent::WindowEvent { event: Resumed, .. } => Some(true),
        _ => None,
    }
}

#[cfg(not(mobile))]
fn lifecycle_change(event: &RunEvent) -> Option<bool> {
    match event {
        RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::Destroyed,
            ..
        } if label == "main" => Some(false),
        RunEvent::WindowEvent {
            label,
            event: tauri::WindowEvent::Focused(true),
            ..
        } if label == "main" => Some(true),
        RunEvent::Exit => Some(false),
        _ => None,
    }
}

pub fn follow_app_lifecycle(app: &AppHandle, event: RunEvent) {
    let Some(foreground) = lifecycle_change(&event) else {
        return;
    };
    log::info!("App {}", if foreground { "resumed" } else { "suspended" });
    if let Some(state) = app.try_state::<AppForeground>() {
        state.set(foreground);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_in_the_foreground_and_subscribers_follow_changes() {
        let foreground = AppForeground::new();
        let subscriber = foreground.subscribe();
        assert!(*subscriber.borrow());
        foreground.set(false);
        assert!(!*subscriber.borrow());
        foreground.set(true);
        assert!(*subscriber.borrow());
    }
}
