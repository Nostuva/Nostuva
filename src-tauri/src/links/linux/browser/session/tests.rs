use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::*;
use crate::links::browser::{
    BrowserCapabilities, BrowserNetworkScope, BrowserProfileKey, BrowserSiteInventory,
    SavedLocalHttpSupport,
};
use crate::links::capture::CaptureRequest;
use crate::links::linux::native::tests::Fixture;
use crate::links::worker::LinkCaptureRunner;

#[link(name = "gdk-3")]
extern "C" {
    fn gdk_x11_window_get_xid(window: *mut gtk::gdk::ffi::GdkWindow) -> std::os::raw::c_ulong;
}

struct FocusObservation {
    at: Instant,
    foreground: Option<bool>,
    key: String,
}

#[derive(Default)]
struct Observer {
    actions: Mutex<Vec<BrowserAction>>,
    focus: Mutex<Vec<FocusObservation>>,
}

impl BrowserObserver for Observer {
    fn observe(&self, action: BrowserAction) {
        let focus = match &action {
            BrowserAction::AvailabilityUnresolved { key } => Some((key, None)),
            BrowserAction::AvailabilityChanged { key, foreground } => {
                Some((key, Some(*foreground)))
            }
            _ => None,
        };
        if let Some((key, foreground)) = focus {
            self.focus.lock().unwrap().push(FocusObservation {
                at: Instant::now(),
                foreground,
                key: key.session_id.clone(),
            });
        }
        self.actions.lock().unwrap().push(action);
    }
}

async fn await_focus_resolved(observer: &Observer) {
    loop {
        let pending_since = observer
            .focus
            .lock()
            .unwrap()
            .last()
            .filter(|event| event.foreground.is_none())
            .map(|event| event.at);
        let Some(started) = pending_since else {
            break;
        };
        assert!(
            started.elapsed() < Duration::from_millis(200),
            "Focus resolution exceeded its bound"
        );
        gtk::glib::timeout_future(Duration::from_millis(5)).await;
    }
    assert_focus_resolved(observer);
}

fn assert_focus_resolved(observer: &Observer) {
    let focus = observer.focus.lock().unwrap();
    for (index, unresolved) in focus
        .iter()
        .enumerate()
        .filter(|(_, event)| event.foreground.is_none())
    {
        let answer = focus
            .iter()
            .skip(index + 1)
            .find(|event| event.key == unresolved.key && event.foreground.is_some())
            .expect("Focus resolution was never answered");
        assert!(
            answer.at.duration_since(unresolved.at) <= Duration::from_millis(200),
            "Focus resolution exceeded its bound"
        );
    }
}

async fn await_background(observer: &Observer, start: usize) -> Duration {
    until(|| {
        observer
            .focus
            .lock()
            .unwrap()
            .iter()
            .skip(start)
            .any(|event| event.foreground == Some(false))
    })
    .await;
    let focus = observer.focus.lock().unwrap();
    let events = &focus[start..];
    assert_eq!(events.first().unwrap().foreground, None);
    assert!(events
        .iter()
        .all(|event| event.key == events[0].key && event.foreground != Some(true)));
    let answers = events
        .iter()
        .filter(|event| event.foreground == Some(false))
        .collect::<Vec<_>>();
    assert_eq!(answers.len(), 1);
    let elapsed = answers[0].at.duration_since(events[0].at);
    assert!((Duration::from_millis(140)..=Duration::from_millis(200)).contains(&elapsed));
    elapsed
}

async fn until(mut condition: impl FnMut() -> bool) {
    let started = Instant::now();
    while !condition() {
        assert!(
            started.elapsed() < Duration::from_secs(15),
            "Native preparation condition timed out"
        );
        gtk::glib::timeout_future(Duration::from_millis(20)).await;
    }
}

fn write_new(path: &Path, bytes: &[u8]) {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .unwrap();
    file.write_all(bytes).unwrap();
}

fn page() -> String {
    r#"<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<style>html,body{margin:0;background:#fff;color:#111;font:24px sans-serif}h1,p{padding:20px}button{position:absolute;left:20px;top:20px;width:240px;height:80px;font:20px sans-serif}#ready{padding-top:120px}</style>
<a id="refused" href="http://unrelated.invalid/refused" style="position:absolute;left:300px;top:20px">Refused fixture link</a><a href="/slow" style="position:absolute;left:570px;top:20px">Slow page</a><a href="/next" style="position:absolute;left:800px;top:20px">Next page</a>
<button id="prepare">Dismiss fixture banner</button><h1 id="ready">Preparation pending</h1><p>One document, two capture sizes.</p>
<script>
window.name=window.name||'initial';
function report(){fetch('/state?width='+innerWidth+'&marker='+window.name,{cache:'no-store'}).catch(()=>{});}
document.querySelector('#prepare').onclick=function(){window.name='prepared';this.remove();document.querySelector('#ready').textContent='Preparation retained';document.cookie='prepared=fixture; path=/';fetch('/prepared').catch(()=>{});report();};
document.querySelector('#refused').onclick=()=>fetch('/refusal-attempt').catch(()=>{});addEventListener('resize',report);report();
</script>"#.into()
}

fn request(
    url: String,
    key: BrowserSessionKey,
    profile: BrowserProfileKey,
) -> BrowserSessionRequest {
    BrowserSessionRequest::new(
        key,
        CaptureRequest {
            job_id: uuid::Uuid::new_v4().to_string(),
            target: CaptureTarget::Ordinary {
                memory_id: uuid::Uuid::new_v4().simple().to_string(),
            },
            url,
            fetch_generation: uuid::Uuid::new_v4().to_string(),
            capture_generation: uuid::Uuid::new_v4().to_string(),
        },
        false,
        BrowserNetworkScope::PublicOnly,
        Some(profile),
        BrowserCapabilities {
            prepared_screenshots: true,
            kept_profile: true,
            memory_only: true,
            site_inventory: BrowserSiteInventory::CookieSites,
            saved_local_http: SavedLocalHttpSupport::Unavailable,
        },
    )
    .unwrap()
}

fn click_point(session: &Session, view_x: i32, view_y: i32) -> u64 {
    let native = session.window.window().unwrap();
    let window_id = unsafe { gdk_x11_window_get_xid(native.as_ptr()) };
    assert_ne!(window_id, 0);
    let target = window_id.to_string();
    for (arguments, expected) in [
        (
            vec!["getwindowpid", &target],
            std::process::id().to_string(),
        ),
        (
            vec!["getwindowname", &target],
            "Prepared browser fixture".into(),
        ),
        (vec!["getactivewindow"], target.clone()),
    ] {
        let output = Command::new("xdotool").args(arguments).output().unwrap();
        assert!(output.status.success());
        assert_eq!(String::from_utf8(output.stdout).unwrap().trim(), expected);
    }
    let (x, y) = session
        .view
        .translate_coordinates(&session.window, view_x, view_y)
        .unwrap();
    let result = Command::new("xdotool")
        .args([
            "mousemove",
            "--window",
            &target,
            &x.to_string(),
            &y.to_string(),
            "click",
            "1",
        ])
        .status()
        .unwrap();
    assert!(result.success());
    window_id as u64
}

async fn prepared_pair(
    evidence: &Path,
    application: &gtk::Application,
    main: &gtk::ApplicationWindow,
) {
    let private = evidence.parent().unwrap().join("private-native");
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&private)
        .unwrap();
    let fixture = Fixture::new(Arc::new(|request| {
        if request.starts_with("GET /slow ") {
            std::thread::sleep(Duration::from_secs(3));
        }
        (200, Vec::new(), page())
    }));
    let key = BrowserSessionKey {
        session_id: uuid::Uuid::new_v4().to_string(),
    };
    let profile = BrowserProfileKey {
        profile_id: uuid::Uuid::new_v4().to_string(),
        revision: 0,
    };
    let profiles = private.join("link-browser/profiles");
    let observer = Arc::new(Observer::default());
    let runner = Arc::new(LinkCaptureRunner::new());
    let reservation_runner = runner.clone();
    let reservation = tauri::async_runtime::spawn(async move {
        reservation_runner
            .reserve_manual(&CaptureCancellation::default())
            .await
            .unwrap()
    })
    .await
    .unwrap();
    let source = format!("{}/page", fixture.origin);
    main.present();
    until(|| main.is_active()).await;
    begin_owned(
        Some(main.clone().upcast()),
        request(source.clone(), key.clone(), profile.clone()),
        CaptureCancellation::default(),
        observer.clone(),
        profiles.clone(),
        private.join("filters"),
        NavigationAdmission::fixture(&fixture.origin).unwrap(),
    )
    .await
    .unwrap();
    let session = get(&key).unwrap();
    session.window.set_title("Prepared browser fixture");
    session.window.present();
    until(|| {
        !session.page.borrow().loading && session.foreground.get() && session.window.is_active()
    })
    .await;
    gtk::glib::timeout_future(Duration::from_millis(300)).await;
    assert!(!observer
        .actions
        .lock()
        .unwrap()
        .iter()
        .any(|action| matches!(
            action,
            BrowserAction::AvailabilityChanged {
                foreground: false,
                ..
            }
        )));
    await_focus_resolved(&observer).await;
    let view_identity = session.view.as_ptr() as usize;
    let user_agent = WebViewExt::settings(&session.view)
        .unwrap()
        .user_agent()
        .map(|value| value.to_string());
    let window_id = click_point(&session, 100, 55);
    until(|| fixture.paths().iter().any(|path| path == "/prepared")).await;
    let generation = session.page.borrow().document_generation;
    assert!(observer
        .actions
        .lock()
        .unwrap()
        .iter()
        .rev()
        .find_map(|action| match action {
            BrowserAction::PageChanged(page) => Some(page.document_generation),
            _ => None,
        })
        .is_some_and(|observed| observed == generation));
    let store = super::super::storage::kept(&profiles, &profile).unwrap();
    let sites = store.list_sites().await.unwrap();
    assert_eq!(sites.len(), 1);
    assert_eq!(sites[0].host, "127.0.0.1");
    let profile_path = profiles.join(&profile.profile_id);
    until(|| profile_path.join("cookies.sqlite").is_file()).await;
    for path in [
        &profiles,
        &profile_path,
        &profile_path.join("data"),
        &profile_path.join("cache"),
    ] {
        assert_eq!(
            std::fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
    assert!(matches!(
        capture_pair(
            BrowserPairRequest {
                key: key.clone(),
                document_generation: generation + 1
            },
            CaptureCancellation::default()
        )
        .await,
        Err(BrowserError::Stale)
    ));
    let captured = capture_pair(
        BrowserPairRequest {
            key: key.clone(),
            document_generation: generation,
        },
        CaptureCancellation::default(),
    )
    .await
    .unwrap();
    captured.output.validate().unwrap();
    assert_eq!(captured.viewed_url, source);
    assert_eq!(captured.document_generation, generation);
    assert!(captured.output.rendered_page.is_none());
    let mut shots = Vec::new();
    for image in &captured.output.screenshots {
        let role = match image.role {
            crate::links::model::ScreenshotRole::Phone => "phone",
            crate::links::model::ScreenshotRole::Desktop => "desktop",
        };
        write_new(&evidence.join(format!("prepared-{role}.png")), &image.bytes);
        shots.push(serde_json::json!({"role":role,"width":image.width,"height":image.height,"bytes":image.bytes.len()}));
    }
    assert_eq!(session.view.as_ptr() as usize, view_identity);
    assert_eq!(
        WebViewExt::settings(&session.view)
            .unwrap()
            .user_agent()
            .map(|value| value.to_string()),
        user_agent
    );
    assert_eq!(
        fixture
            .paths()
            .iter()
            .filter(|path| path.as_str() == "/page")
            .count(),
        1
    );
    for width in [390, 1440] {
        assert!(fixture
            .paths()
            .iter()
            .any(|path| path == &format!("/state?width={width}&marker=prepared")));
    }
    let background = gtk::Window::new(gtk::WindowType::Toplevel);
    background.set_title("Owned background control");
    background.set_default_size(320, 240);
    let background_start = observer.focus.lock().unwrap().len();
    background.show_all();
    background.present();
    until(|| !session.foreground.get()).await;
    assert!(!session.view.is_sensitive());
    let background_resolution = await_background(&observer, background_start).await;
    assert!(!session.foreground.get() && !session.view.is_sensitive());
    pause(key.clone()).await.unwrap();
    assert!(!session.window.is_visible());
    assert_eq!(session.view.as_ptr() as usize, view_identity);
    assert!(matches!(
        capture_pair(
            BrowserPairRequest {
                key: key.clone(),
                document_generation: generation
            },
            CaptureCancellation::default()
        )
        .await,
        Err(BrowserError::Busy)
    ));
    main.present();
    until(|| session.foreground.get()).await;
    let resumed = resume(key.clone()).await.unwrap();
    assert_eq!(resumed.viewed_url, source);
    assert_eq!(resumed.document_generation, generation);
    assert_eq!(
        fixture
            .paths()
            .iter()
            .filter(|path| path.as_str() == "/page")
            .count(),
        1
    );
    session.window.present();
    until(|| session.window.is_active()).await;
    let pair_token = CaptureCancellation::default();
    let monitor = async {
        until(|| session.view.allocated_width() == 1440 && *session.pair_active.borrow()).await;
        let active_pair = session.pair_token.borrow().as_ref().unwrap().clone();
        let background_start = observer.focus.lock().unwrap().len();
        background.present();
        until(|| !session.foreground.get()).await;
        assert!(active_pair.is_cancelled());
        assert!(!session.view.is_sensitive());
        let resolution = await_background(&observer, background_start).await;
        assert!(!session.foreground.get() && !session.view.is_sensitive());
        pause(key.clone()).await.unwrap();
        resolution
    };
    let interrupted = capture_pair(
        BrowserPairRequest {
            key: key.clone(),
            document_generation: generation,
        },
        pair_token,
    );
    let (interrupted, pair_background_resolution) = tokio::join!(interrupted, monitor);
    assert!(matches!(
        interrupted,
        Err(BrowserError::Cancelled) | Err(BrowserError::Busy)
    ));
    assert!(session.paused.get());
    assert!(!*session.pair_active.borrow());
    assert!(session.pair_token.borrow().is_none());
    assert_eq!(session.view.as_ptr() as usize, view_identity);
    assert_eq!(
        fixture
            .paths()
            .iter()
            .filter(|path| path.as_str() == "/page")
            .count(),
        1
    );
    main.present();
    until(|| session.foreground.get()).await;
    resume(key.clone()).await.unwrap();
    session.window.present();
    until(|| session.window.is_active()).await;
    let pending_before_refusal = session.pending.borrow().len();
    click_point(&session, 360, 30);
    until(|| {
        fixture
            .paths()
            .iter()
            .any(|path| path == "/refusal-attempt")
    })
    .await;
    until(|| session.pending.borrow().len() > pending_before_refusal).await;
    let pending = session.pending.borrow_mut().drain(..).collect::<Vec<_>>();
    for completion in pending {
        tokio::select! {
            result = completion => { result.unwrap(); }
            _ = gtk::glib::timeout_future(Duration::from_secs(10)) => panic!("Navigation decision did not complete"),
        }
    }
    assert!(session.check().is_ok() && session.state.borrow().failure.is_none());
    assert_eq!(session.page.borrow().viewed_url, source);
    assert!(!fixture.paths().iter().any(|path| path == "/refused"));
    click_point(&session, 610, 30);
    until(|| fixture.paths().iter().any(|path| path == "/slow")).await;
    click_point(&session, 850, 30);
    until(|| !session.page.borrow().loading && session.page.borrow().viewed_url.ends_with("/next"))
        .await;
    assert!(session.check().is_ok() && session.state.borrow().failure.is_none());
    assert!(!observer.actions.lock().unwrap().iter().any(|action| matches!(action, BrowserAction::PageChanged(page) if !page.loading && page.viewed_url.ends_with("/slow"))));
    await_focus_resolved(&observer).await;
    close(key.clone()).await.unwrap();
    close(key.clone()).await.unwrap();
    assert!(get(&key).is_err());
    assert!(*session.closed.borrow());
    let closed_callbacks = observer.actions.lock().unwrap().len();
    gtk::glib::timeout_future(Duration::from_millis(250)).await;
    assert_eq!(observer.actions.lock().unwrap().len(), closed_callbacks);
    store.delete_all().await.unwrap();
    assert!(store.list_sites().await.unwrap().is_empty());
    reservation.release_after_cleanup();
    assert!(!runner.producer_requires_restart());
    unsafe {
        background.destroy();
    }
    let focus = observer.focus.lock().unwrap();
    let focus_start = focus
        .first()
        .map(|event| event.at)
        .unwrap_or_else(Instant::now);
    let focus_timeline = focus.iter().map(|event| serde_json::json!({"elapsedMs":event.at.duration_since(focus_start).as_secs_f64()*1000.0,"sessionId":event.key,"foreground":event.foreground})).collect::<Vec<_>>();
    let page_events = observer.actions.lock().unwrap().iter().filter_map(|action| match action {
        BrowserAction::PageChanged(page) => Some(serde_json::json!({"viewedUrl":page.viewed_url,"generation":page.document_generation,"loading":page.loading})),
        _ => None,
    }).collect::<Vec<_>>();
    let report = serde_json::json!({
        "status":"native-prepared-pair-and-pause-passed","backend":gtk::gdk::Display::default().unwrap().name().as_str(),
        "key":key,"viewIdentity":view_identity,"windowId":window_id,"documentGeneration":generation,
        "nativeBackgroundFallbackObserved":true,
        "backgroundResolutionMs":[background_resolution.as_secs_f64()*1000.0,pair_background_resolution.as_secs_f64()*1000.0],
        "savedSource":source,"viewedUrl":captured.viewed_url,"fixedUserAgent":user_agent,"pairElapsedMs":captured.elapsed_ms,
        "shots":shots,"focusTimeline":focus_timeline,"pageEvents":page_events,"mainDocumentRequests":1,"nativeInputPrepared":true,"pauseRetainedView":true,
        "secondShotBackgroundDiscardedPair":true,"closeAwaited":true,"producerReleasedAfterCleanup":true,
        "refusedLinkKeptSession":true,"supersededNavigationKeptSession":true,"noCallbacksAfterClose":true,
        "noSpuriousBackgroundDuringPresentation":true,"keptCookieHost":"127.0.0.1","profileDirectories0700":true,"deleteAllCookieInventoryEmpty":true,
        "scope":"Actual GTK/WebKit native backend and X11 input; shared controller commands, expiry and integrated app acceptance are not exercised"
    });
    write_new(
        &evidence.join("prepared-session.json"),
        serde_json::to_string_pretty(&report).unwrap().as_bytes(),
    );
    assert_eq!(application.windows().len(), 1);
}

#[test]
fn native_prepared_session_on_owned_display() {
    let expected = std::env::var("NOSTUVA_CAPTURE_OWNED_DISPLAY").expect("Owned display required");
    let path = PathBuf::from(
        std::env::var("NOSTUVA_BROWSER_NATIVE_EVIDENCE").expect("Fresh evidence path required"),
    );
    assert!(path.is_absolute());
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&path)
        .unwrap();
    gtk::init().unwrap();
    assert_eq!(
        gtk::gdk::Display::default().unwrap().name().as_str(),
        expected
    );
    assert!(expected.starts_with(':'));
    let application = gtk::Application::new(
        Some("com.nostuva.probe.prepared"),
        gtk::gio::ApplicationFlags::NON_UNIQUE,
    );
    application
        .register(None::<&gtk::gio::Cancellable>)
        .unwrap();
    let main = gtk::ApplicationWindow::new(&application);
    main.set_title("Owned preparation controller");
    main.set_default_size(400, 300);
    main.show_all();
    gtk::glib::MainContext::default().block_on(prepared_pair(&path, &application, &main));
    unsafe {
        main.destroy();
    }
    assert!(SESSIONS.with(|sessions| sessions.borrow().is_empty()));
}

#[test]
fn native_returned_pair_hold_on_owned_display() {
    let expected = std::env::var("NOSTUVA_CAPTURE_OWNED_DISPLAY").expect("Owned display required");
    let evidence = PathBuf::from(
        std::env::var("NOSTUVA_BROWSER_NATIVE_EVIDENCE").expect("Fresh evidence path required"),
    );
    assert!(evidence.is_absolute());
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&evidence)
        .unwrap();
    gtk::init().unwrap();
    assert_eq!(
        gtk::gdk::Display::default().unwrap().name().as_str(),
        expected
    );
    assert!(expected.starts_with(':'));
    let application = gtk::Application::new(
        Some("com.nostuva.probe.closehold"),
        gtk::gio::ApplicationFlags::NON_UNIQUE,
    );
    application
        .register(None::<&gtk::gio::Cancellable>)
        .unwrap();
    let main = gtk::ApplicationWindow::new(&application);
    main.set_title("Owned close hold controller");
    main.set_default_size(400, 300);
    main.show_all();
    gtk::glib::MainContext::default().block_on(async {
        let process = crate::links::browser::AppAvailabilitySource::new();
        let monitor = crate::links::linux::lifetime::NativeHoldMonitor::start(application.clone(), process.clone());
        main.present();
        until(|| main.is_active()).await;
        let key = BrowserSessionKey { session_id: uuid::Uuid::new_v4().to_string() };
        let profile = BrowserProfileKey { profile_id: uuid::Uuid::new_v4().to_string(), revision: 0 };
        let harness = crate::links::browser::native_hold::Harness::new(key.clone(), process);
        let fixture = Fixture::html(page());
        let source = format!("{}/hold", fixture.origin);
        let library_directory = evidence.clone();
        let library_url = source.clone();
        let library = tauri::async_runtime::spawn(crate::links::browser::native_hold::library(library_directory, library_url)).await.unwrap();
        let runner = Arc::new(LinkCaptureRunner::new());
        let reserve = runner.clone();
        let reservation = tauri::async_runtime::spawn(async move { reserve.reserve_manual(&CaptureCancellation::default()).await.unwrap() }).await.unwrap();
        begin_owned(Some(main.clone().upcast()), request(source.clone(), key.clone(), profile), CaptureCancellation::default(), harness.observer(), evidence.join("profiles"), evidence.join("filters"), NavigationAdmission::fixture(&fixture.origin).unwrap()).await.unwrap();
        let session = get(&key).unwrap();
        until(|| !session.page.borrow().loading && session.foreground.get() && session.window.is_active()).await;
        gtk::glib::timeout_future(Duration::from_millis(200)).await;
        let generation = session.page.borrow().document_generation;
        let captured = capture_pair(BrowserPairRequest { key: key.clone(), document_generation: generation }, harness.begin_pair()).await.unwrap();
        captured.output.validate().unwrap();
        let before = monitor.trace().as_array().unwrap().len();
        let (request_close, close_requested) = tokio::sync::oneshot::channel();
        let finished = tauri::async_runtime::spawn(harness.finish(reservation, captured.output, library, request_close));
        let closed = close_requested.await.unwrap();
        close(key.clone()).await.unwrap();
        main.present();
        closed.send(Ok(())).unwrap();
        let memory = finished.await.unwrap().unwrap();
        assert!(get(&key).is_err());
        assert!(runner.allows_work(true));
        assert!(!runner.producer_requires_restart());
        let trace = monitor.trace();
        let close_trace = &trace.as_array().unwrap()[before..];
        assert!(close_trace.iter().any(|event| event["kind"] == "unresolved"));
        assert!(close_trace.iter().any(|event| matches!(event["kind"].as_str(), Some("resolve-foreground" | "recheck-foreground")) && event["accepted"] == true));
        write_new(&evidence.join("normal-close-hold.json"), serde_json::to_string_pretty(&serde_json::json!({ "status": "passed", "memoryId": memory, "savedScreenshots": 2, "nativeCloseConfirmed": true, "producerReleasedAfterCommit": true, "processFocusTrace": trace, "scope": "Actual GTK/WebKit capture and close, production focus monitor and shared finalizer/guarded sink. Initial logind active/unlocked reading is supplied by the test harness; this is not lock/sleep acceptance or packaged browser UI." })).unwrap().as_bytes());
        drop(monitor);
    });
    unsafe {
        main.destroy();
    }
    assert!(SESSIONS.with(|sessions| sessions.borrow().is_empty()));
}
