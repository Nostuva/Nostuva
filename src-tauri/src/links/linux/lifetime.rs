mod logind;
mod state;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gtk::prelude::*;
use tauri::Manager;

use crate::links::browser::AppAvailabilitySource;

use state::NativeGate;

thread_local! {
    static PROCESS: RefCell<Option<Rc<NativeMonitor>>> = const { RefCell::new(None) };
}

struct WindowSignals {
    window: gtk::Window,
    signals: Vec<gtk::glib::SignalHandlerId>,
    focused: Cell<bool>,
}

struct NativeMonitor {
    application: gtk::Application,
    gate: Arc<NativeGate>,
    windows: RefCell<HashMap<usize, WindowSignals>>,
    application_signals: RefCell<Vec<gtk::glib::SignalHandlerId>>,
    stopped: Cell<bool>,
    ui_task: RefCell<Option<gtk::glib::JoinHandle<()>>>,
    lock_task: RefCell<Option<tauri::async_runtime::JoinHandle<()>>>,
}

impl NativeMonitor {
    fn new(application: gtk::Application, gate: Arc<NativeGate>) -> Rc<Self> {
        let monitor = Rc::new(Self {
            application,
            gate,
            windows: RefCell::new(HashMap::new()),
            application_signals: RefCell::new(Vec::new()),
            stopped: Cell::new(false),
            ui_task: RefCell::new(None),
            lock_task: RefCell::new(None),
        });
        for window in monitor.application.windows() {
            monitor.add_window(&window);
        }
        let weak = Rc::downgrade(&monitor);
        let added = monitor.application.connect_window_added(move |_, window| {
            if let Some(monitor) = weak.upgrade().filter(|monitor| !monitor.stopped.get()) {
                monitor.add_window(window);
                monitor.sample();
            }
        });
        let weak = Rc::downgrade(&monitor);
        let removed = monitor
            .application
            .connect_window_removed(move |_, window| {
                if let Some(monitor) = weak.upgrade().filter(|monitor| !monitor.stopped.get()) {
                    monitor.remove_window(window);
                    monitor.sample();
                }
            });
        let weak = Rc::downgrade(&monitor);
        let shutdown = monitor.application.connect_shutdown(move |_| {
            if let Some(monitor) = weak.upgrade() {
                monitor.stop();
            }
            PROCESS.with(|process| process.borrow_mut().take());
        });
        monitor
            .application_signals
            .replace(vec![added, removed, shutdown]);
        let weak = Rc::downgrade(&monitor);
        let mut changes = monitor.gate.changes();
        let task = gtk::glib::MainContext::default().spawn_local(async move {
            while changes.changed().await.is_ok() {
                let Some(monitor) = weak.upgrade() else {
                    break;
                };
                if monitor.stopped.get() {
                    break;
                }
                monitor.sample();
            }
        });
        monitor.ui_task.replace(Some(task));
        monitor.sample();
        monitor
    }

    fn foreground(&self) -> bool {
        self.windows.borrow().values().any(|entry| {
            entry.window.is_visible() && entry.window.is_active() && entry.focused.get()
        })
    }

    fn sample(self: &Rc<Self>) {
        if self.stopped.get() {
            return;
        }
        let Some(epoch) = self.gate.observe_focus(self.foreground()) else {
            return;
        };
        let weak = Rc::downgrade(self);
        gtk::glib::timeout_add_local_once(Duration::from_millis(150), move || {
            if let Some(monitor) = weak.upgrade().filter(|monitor| !monitor.stopped.get()) {
                monitor.gate.recheck(epoch, monitor.foreground());
            }
        });
    }

    fn focus(self: &Rc<Self>, id: usize, focused: bool, gained: bool) {
        if self.stopped.get() {
            return;
        }
        if let Some(entry) = self.windows.borrow().get(&id) {
            entry.focused.set(focused);
        }
        if gained && focused {
            self.gate.focus_regained();
        }
        self.sample();
    }

    fn add_window(self: &Rc<Self>, window: &gtk::Window) {
        let id = window.as_ptr() as usize;
        if self.windows.borrow().contains_key(&id) {
            return;
        }
        let mut signals = Vec::new();
        let weak = Rc::downgrade(self);
        signals.push(window.connect_is_active_notify(move |window| {
            if let Some(monitor) = weak.upgrade() {
                monitor.focus(id, window.is_active(), false);
            }
        }));
        let weak = Rc::downgrade(self);
        signals.push(window.connect_focus_in_event(move |_, _| {
            if let Some(monitor) = weak.upgrade() {
                monitor.focus(id, true, true);
            }
            gtk::glib::Propagation::Proceed
        }));
        let weak = Rc::downgrade(self);
        signals.push(window.connect_focus_out_event(move |_, _| {
            if let Some(monitor) = weak.upgrade() {
                monitor.focus(id, false, false);
            }
            gtk::glib::Propagation::Proceed
        }));
        for showing in [true, false] {
            let weak = Rc::downgrade(self);
            let handler = move |_: &gtk::Window| {
                if let Some(monitor) = weak.upgrade() {
                    monitor.sample();
                }
            };
            signals.push(if showing {
                window.connect_show(handler)
            } else {
                window.connect_hide(handler)
            });
        }
        self.windows.borrow_mut().insert(
            id,
            WindowSignals {
                window: window.clone(),
                signals,
                focused: Cell::new(window.is_active()),
            },
        );
    }

    fn remove_window(&self, window: &gtk::Window) {
        if let Some(entry) = self
            .windows
            .borrow_mut()
            .remove(&(window.as_ptr() as usize))
        {
            for signal in entry.signals {
                entry.window.disconnect(signal);
            }
        }
    }

    fn stop(&self) {
        if self.stopped.replace(true) {
            return;
        }
        self.gate.background();
        if let Some(task) = self.lock_task.borrow_mut().take() {
            task.abort();
        }
        if let Some(task) = self.ui_task.borrow_mut().take() {
            task.abort();
        }
        for (_, entry) in self.windows.borrow_mut().drain() {
            for signal in entry.signals {
                entry.window.disconnect(signal);
            }
        }
        for signal in self.application_signals.borrow_mut().drain(..) {
            self.application.disconnect(signal);
        }
    }
}

impl Drop for NativeMonitor {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(super) fn start(app: tauri::AppHandle) {
    PROCESS.with(|process| {
        if process.borrow().is_some() {
            return;
        }
        let Some(application) = app
            .get_webview_window("main")
            .and_then(|window| window.gtk_window().ok())
            .and_then(|window| window.application())
        else {
            log::warn!("Linux browser application availability has no native application window");
            return;
        };
        let source = app.state::<AppAvailabilitySource>().inner().clone();
        let gate = NativeGate::new(source);
        let monitor = NativeMonitor::new(application, gate.clone());
        let task = tauri::async_runtime::spawn(logind::watch(gate));
        monitor.lock_task.replace(Some(task));
        process.replace(Some(monitor));
    });
}

pub(super) fn stop() {
    PROCESS.with(|process| {
        let monitor = process.borrow_mut().take();
        if let Some(monitor) = monitor {
            monitor.stop();
        }
    });
}

#[cfg(all(test, feature = "link-capture-native-tests"))]
pub(crate) struct NativeHoldMonitor {
    monitor: Rc<NativeMonitor>,
}

#[cfg(all(test, feature = "link-capture-native-tests"))]
impl NativeHoldMonitor {
    pub fn start(application: gtk::Application, source: AppAvailabilitySource) -> Self {
        let gate = NativeGate::new(source);
        assert!(gate.reading(
            gate.ticket(),
            state::Reading {
                active: true,
                locked: false
            }
        ));
        Self {
            monitor: NativeMonitor::new(application, gate),
        }
    }

    pub fn trace(&self) -> serde_json::Value {
        let (emissions, overflow) = self.monitor.gate.emissions();
        assert!(!overflow);
        serde_json::to_value(emissions).unwrap()
    }
}

#[cfg(all(test, feature = "link-capture-native-tests"))]
impl Drop for NativeHoldMonitor {
    fn drop(&mut self) {
        self.monitor.stop();
    }
}
