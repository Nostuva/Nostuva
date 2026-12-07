use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;

use crate::links::browser::{BrowserError, BrowserPairOutput, BrowserPairRequest};
use crate::links::capture::{CaptureCancellation, CaptureOutput};
use crate::links::linux::native;
use crate::links::model::ScreenshotRole;

use super::Session;

struct PairRestore {
    session: Rc<Session>,
    window_size: (i32, i32),
    maximized: bool,
    width_request: i32,
    height_request: i32,
}

impl PairRestore {
    fn restore(&self) {
        self.session
            .view
            .set_size_request(self.width_request, self.height_request);
        self.session
            .window
            .resize(self.window_size.0, self.window_size.1);
        self.session
            .view
            .set_sensitive(!self.session.paused.get() && self.session.foreground.get());
        if self.maximized {
            self.session.window.maximize();
        }
    }
}

impl Drop for PairRestore {
    fn drop(&mut self) {
        self.restore();
        self.session.pair_token.borrow_mut().take();
        self.session.pair_active.send_replace(false);
    }
}

fn current(
    session: &Session,
    request: &BrowserPairRequest,
    cancellation: &CaptureCancellation,
) -> Result<(), BrowserError> {
    session.check()?;
    if cancellation.is_cancelled() {
        return Err(BrowserError::Cancelled);
    }
    if session.paused.get() || !session.foreground.get() {
        return Err(BrowserError::Busy);
    }
    let page = session.page.borrow();
    if page.loading || page.document_generation != request.document_generation {
        return Err(BrowserError::Stale);
    }
    Ok(())
}

async fn resize(
    session: &Session,
    role: ScreenshotRole,
    request: &BrowserPairRequest,
    cancellation: &CaptureCancellation,
) -> Result<(), BrowserError> {
    let (width, height) = role.css_size();
    session.window.unmaximize();
    session.view.set_size_request(width as i32, height as i32);
    session.window.resize(width as i32, height as i32);
    let started = Instant::now();
    let mut stable = 0;
    while started.elapsed() < Duration::from_secs(5) {
        current(session, request, cancellation)?;
        gtk::glib::timeout_future(Duration::from_millis(50)).await;
        if session.view.allocated_width() == width as i32
            && session.view.allocated_height() == height as i32
        {
            stable += 1;
            if stable == 2 {
                return Ok(());
            }
        } else {
            stable = 0;
            session.window.resize(width as i32, height as i32);
        }
    }
    Err(BrowserError::Busy)
}

pub(super) async fn capture(
    session: Rc<Session>,
    request: BrowserPairRequest,
    cancellation: CaptureCancellation,
) -> Result<BrowserPairOutput, BrowserError> {
    current(&session, &request, &cancellation)?;
    if *session.pair_active.borrow() {
        return Err(BrowserError::Busy);
    }
    let started = Instant::now();
    let restore = PairRestore {
        window_size: session.window.size(),
        maximized: session.window.is_maximized(),
        width_request: session.view.width_request(),
        height_request: session.view.height_request(),
        session: session.clone(),
    };
    session.pair_active.send_replace(true);
    session.pair_token.replace(Some(cancellation.clone()));
    session.view.set_sensitive(false);
    let result = async {
        let mut screenshots = Vec::with_capacity(2);
        for role in ScreenshotRole::ALL {
            current(&session, &request, &cancellation)?;
            resize(&session, role, &request, &cancellation).await?;
            native::wait_ready(session.state.subscribe(), &cancellation)
                .await
                .map_err(|_| {
                    if cancellation.is_cancelled() {
                        BrowserError::Cancelled
                    } else {
                        BrowserError::NativeFailure
                    }
                })?;
            current(&session, &request, &cancellation)?;
            let image = native::snapshot_view(&session.view, &session.state, role, &cancellation)
                .await
                .map_err(|_| {
                    if cancellation.is_cancelled() {
                        BrowserError::Cancelled
                    } else {
                        BrowserError::NativeFailure
                    }
                })?;
            current(&session, &request, &cancellation)?;
            screenshots.push(image);
        }
        let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let output = CaptureOutput {
            screenshots,
            rendered_page: None,
        };
        output.validate().map_err(|_| {
            if cancellation.is_cancelled() {
                BrowserError::Cancelled
            } else {
                BrowserError::NativeFailure
            }
        })?;
        let page = session.page.borrow().clone();
        Ok(BrowserPairOutput {
            key: request.key,
            viewed_url: page.viewed_url,
            document_generation: page.document_generation,
            elapsed_ms,
            output,
        })
    }
    .await;
    restore.restore();
    gtk::glib::timeout_future(Duration::from_millis(50)).await;
    drop(restore);
    result
}
