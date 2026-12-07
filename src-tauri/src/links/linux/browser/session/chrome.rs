use std::rc::Rc;

use gtk::prelude::*;
use webkit2gtk::{LoadEvent, WebViewExt};

use crate::links::browser::{BrowserAction, BrowserError};
use crate::links::capture::CaptureTarget;

use super::Session;

fn interactive(session: &Session) -> bool {
    session.check().is_ok()
        && session.foreground.get()
        && !session.paused.get()
        && !*session.pair_active.borrow()
}

fn origin(value: &str) -> String {
    reqwest::Url::parse(value)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"))
        .map(|url| url.origin().ascii_serialization())
        .unwrap_or_else(|| "No page origin".into())
}

fn changed(session: &Session, generation: bool) {
    if session.closing.get() {
        return;
    }
    let page = {
        let mut page = session.page.borrow_mut();
        if generation {
            let Some(next) = page.document_generation.checked_add(1) else {
                drop(page);
                session.cancel_pair();
                session.lifetime.cancel();
                session.failure(BrowserError::Stale);
                return;
            };
            page.document_generation = next;
            session.cancel_pair();
        }
        page.can_go_back = session.view.can_go_back();
        page.clone()
    };
    session.emit(BrowserAction::PageChanged(page));
}

fn active_window(session: &Session) -> bool {
    session.window.application().map_or_else(
        || session.window.is_active(),
        |application| {
            application
                .windows()
                .iter()
                .any(|window| window.is_active())
        },
    )
}

fn publish_availability(session: &Session, foreground: bool) {
    session.foreground.set(foreground);
    if !session.closing.get()
        && session.reported_foreground.replace(Some(foreground)) != Some(foreground)
    {
        if !foreground {
            session.cancel_pair();
        }
        session.emit(BrowserAction::AvailabilityChanged {
            key: session.request.key().clone(),
            foreground,
        });
    }
}

pub(super) fn availability(session: &Rc<Session>) {
    if session.closing.get() {
        return;
    }
    if active_window(session) {
        session
            .availability_epoch
            .set(session.availability_epoch.get().wrapping_add(1));
        session.focus_resolution.set(None);
        session
            .view
            .set_sensitive(!session.paused.get() && !*session.pair_active.borrow());
        publish_availability(session, true);
        return;
    }
    session.foreground.set(false);
    session.cancel_pair();
    session.view.set_sensitive(false);
    if session.focus_resolution.get().is_some() {
        return;
    }
    let epoch = session.availability_epoch.get().wrapping_add(1);
    session.availability_epoch.set(epoch);
    session
        .focus_resolution
        .set(Some(std::time::Instant::now()));
    session.reported_foreground.set(None);
    session.emit(BrowserAction::AvailabilityUnresolved {
        key: session.request.key().clone(),
    });
    let weak = Rc::downgrade(session);
    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
        if let Some(session) = weak.upgrade() {
            if session.availability_epoch.get() == epoch {
                session.focus_resolution.set(None);
                let foreground = active_window(&session);
                if foreground {
                    session
                        .view
                        .set_sensitive(!session.paused.get() && !*session.pair_active.borrow());
                }
                publish_availability(&session, foreground);
            }
        }
    });
}

pub(super) fn install(session: &Rc<Session>, parent: Option<gtk::Window>) {
    let header = gtk::HeaderBar::new();
    header.set_show_close_button(true);
    let address = gtk::Label::new(Some(&origin(session.request.initial_url())));
    address.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    address.set_width_chars(1);
    header.set_custom_title(Some(&address));
    let back = gtk::Button::from_icon_name(Some("go-previous-symbolic"), gtk::IconSize::Button);
    back.set_tooltip_text(Some("Back"));
    header.pack_start(&back);
    let capture = gtk::Button::with_label("Capture");
    header.pack_end(&capture);
    let weak = Rc::downgrade(session);
    back.connect_clicked(move |_| {
        if let Some(session) = weak.upgrade().filter(|session| interactive(session)) {
            if session.view.can_go_back() {
                session.view.go_back();
            }
        }
    });
    let weak = Rc::downgrade(session);
    capture.connect_clicked(move |_| {
        if let Some(session) = weak.upgrade().filter(|session| interactive(session)) {
            let page = session.page.borrow().clone();
            if !page.loading {
                session.emit(BrowserAction::CaptureRequested(page));
            }
        }
    });
    if matches!(
        session.request.source().target,
        CaptureTarget::Ordinary { .. }
    ) {
        let menu = gtk::Menu::new();
        for (label, enabled) in [
            (
                format!(
                    "Use login from {} for captures",
                    origin(&session.request.source().url)
                ),
                true,
            ),
            (
                "Stop using this site's login for captures".to_string(),
                false,
            ),
        ] {
            let item = gtk::MenuItem::with_label(&label);
            let weak = Rc::downgrade(session);
            item.connect_activate(move |_| {
                if let Some(session) = weak.upgrade().filter(|session| interactive(session)) {
                    session.emit(BrowserAction::EnrollmentRequested {
                        key: session.request.key().clone(),
                        enabled,
                    });
                }
            });
            menu.append(&item);
        }
        menu.show_all();
        let login = gtk::MenuButton::new();
        login.set_label("Saved login");
        login.set_popup(Some(&menu));
        header.pack_end(&login);
    }
    session.window.set_titlebar(Some(&header));
    let weak = Rc::downgrade(session);
    session.window.connect_delete_event(move |_, _| {
        if let Some(session) = weak.upgrade() {
            session.emit(BrowserAction::CloseRequested(session.request.key().clone()));
        }
        gtk::glib::Propagation::Stop
    });
    let weak = Rc::downgrade(session);
    session.window.connect_destroy(move |_| {
        if let Some(session) = weak.upgrade() {
            session.failure(BrowserError::NativeFailure);
        }
    });
    let weak = Rc::downgrade(session);
    session.window.connect_is_active_notify(move |_| {
        if let Some(session) = weak.upgrade() {
            availability(&session);
        }
    });
    if let Some(main) = parent {
        session.window.set_application(main.application().as_ref());
        session.window.set_transient_for(Some(&main));
        let weak = Rc::downgrade(session);
        let handler = main.connect_is_active_notify(move |_| {
            if let Some(session) = weak.upgrade() {
                availability(&session);
            }
        });
        session.main_signal.replace(Some((main, handler)));
    }
    let weak = Rc::downgrade(session);
    session.view.connect_uri_notify(move |view| {
        let Some(session) = weak.upgrade() else {
            return;
        };
        let Some(uri) = view.uri() else {
            return;
        };
        let different = session.page.borrow().viewed_url.as_str() != uri.as_str();
        session.page.borrow_mut().viewed_url = uri.to_string();
        address.set_text(&origin(&uri));
        changed(&session, different);
    });
    let weak = Rc::downgrade(session);
    session.view.connect_load_changed(move |_, event| {
        if let Some(session) = weak.upgrade() {
            session.page.borrow_mut().loading = event != LoadEvent::Finished;
            capture.set_sensitive(event == LoadEvent::Finished);
            back.set_sensitive(session.view.can_go_back());
            changed(&session, event == LoadEvent::Started);
        }
    });
    let weak = Rc::downgrade(session);
    let lifetime = session.lifetime.clone();
    let mut state = session.state.subscribe();
    gtk::glib::MainContext::default().spawn_local(async move {
        loop {
            tokio::select! {
                biased;
                _ = lifetime.cancelled() => break,
                result = state.changed() => { if result.is_err() { break; } }
            }
            if state.borrow().failure.is_some() {
                if let Some(session) = weak.upgrade() {
                    session.failure(BrowserError::NativeFailure);
                }
                break;
            }
        }
    });
}
