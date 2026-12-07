use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use super::*;
use crate::links::capture::CaptureTarget;

struct LiveWindows {
    seen: Arc<AtomicBool>,
    source: Option<glib::SourceId>,
}

impl LiveWindows {
    fn new() -> Self {
        let seen = Arc::new(AtomicBool::new(false));
        let record = seen.clone();
        let source = glib::timeout_add_local(Duration::from_millis(20), move || {
            if gtk::Window::list_toplevels()
                .iter()
                .any(|window| window.is_visible() && !window.is::<gtk::OffscreenWindow>())
            {
                record.store(true, Ordering::SeqCst);
            }
            glib::ControlFlow::Continue
        });
        Self {
            seen,
            source: Some(source),
        }
    }

    fn observed(&self) -> bool {
        self.seen.load(Ordering::SeqCst)
    }
}

impl Drop for LiveWindows {
    fn drop(&mut self) {
        self.source.take().unwrap().remove();
    }
}

pub(in crate::links::linux) type Reply =
    Arc<dyn Fn(&str) -> (u16, Vec<(String, String)>, String) + Send + Sync>;

pub(in crate::links::linux) struct Fixture {
    pub(in crate::links::linux) origin: String,
    tcp: Arc<AtomicUsize>,
    requests: Arc<Mutex<Vec<String>>>,
    stopped: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Fixture {
    pub(in crate::links::linux) fn new(reply: Reply) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let tcp = Arc::new(AtomicUsize::new(0));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stopped = Arc::new(AtomicBool::new(false));
        let context = (tcp.clone(), requests.clone(), stopped.clone());
        let thread = std::thread::spawn(move || {
            while !context.2.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        context.0.fetch_add(1, Ordering::SeqCst);
                        serve(stream, &context.1, &reply);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(error) => panic!("Native fixture accept failed: {error}"),
                }
            }
        });
        Self {
            origin,
            tcp,
            requests,
            stopped,
            thread: Some(thread),
        }
    }

    pub(in crate::links::linux) fn html(html: String) -> Self {
        Self::new(Arc::new(move |_| (200, Vec::new(), html.clone())))
    }

    pub(in crate::links::linux) fn paths(&self) -> Vec<String> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter_map(|request| {
                request
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .map(String::from)
            })
            .collect()
    }

    fn connections(&self) -> usize {
        self.tcp.load(Ordering::SeqCst)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.thread.take().unwrap().join().unwrap();
    }
}

fn serve(mut stream: TcpStream, requests: &Mutex<Vec<String>>, reply: &Reply) {
    stream
        .set_read_timeout(Some(Duration::from_secs(1)))
        .unwrap();
    let mut bytes = Vec::new();
    let mut part = [0; 4096];
    while bytes.len() < 16384 {
        match stream.read(&mut part) {
            Ok(0) | Err(_) => return,
            Ok(size) => bytes.extend_from_slice(&part[..size]),
        }
        if bytes.windows(4).any(|part| part == b"\r\n\r\n") {
            break;
        }
    }
    let request = String::from_utf8_lossy(&bytes).into_owned();
    requests.lock().unwrap().push(request.clone());
    let (status, headers, body) = reply(&request);
    let mut response = format!(
        "HTTP/1.1 {status} Fixture\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    if !headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("content-type"))
    {
        response.push_str("Content-Type: text/html\r\n");
    }
    for (name, value) in headers {
        response.push_str(&format!("{name}: {value}\r\n"));
    }
    response.push_str("\r\n");
    response.push_str(&body);
    let _ = stream.write_all(response.as_bytes());
}

fn request(url: String) -> CaptureRequest {
    CaptureRequest {
        job_id: "native-test-job".into(),
        target: CaptureTarget::Ordinary {
            memory_id: "native-test-memory".into(),
        },
        url,
        fetch_generation: "native-test-fetch".into(),
        capture_generation: "native-test-capture".into(),
    }
}

fn page(extra: &str) -> String {
    format!("<!doctype html><meta name=viewport content='width=device-width'><style>html,body{{margin:0;background:white;color:black;font:24px sans-serif}}header{{padding:20px;background:#bfe6f6}}p{{padding:20px}}</style><header>Nostuva native capture</header><p>Both screenshot roles remain readable.</p>{extra}")
}

async fn fixture_capture(fixture: &Fixture, path: &str) -> Result<CaptureOutput, String> {
    capture_fixture_origin(
        request(format!("{}{path}", fixture.origin)),
        CaptureCancellation::default(),
        std::env::temp_dir().join("nostuva-native-capture-test-filter"),
    )
    .await
}

fn assert_pair(output: &CaptureOutput) {
    output.validate().unwrap();
    assert!(output.rendered_page.is_none());
    for shot in &output.screenshots {
        let (width, height) = shot.role.css_size();
        assert_eq!((shot.width, shot.height), (width, height));
        let image = image::load_from_memory(&shot.bytes).unwrap().into_rgba8();
        let colors = image.pixels().map(|pixel| pixel.0).collect::<BTreeSet<_>>();
        assert!(colors.len() > 16);
    }
}

async fn pair_and_cookie_isolation() {
    let fixture = Fixture::new(Arc::new(|_| {
        (
            200,
            vec![(
                "Set-Cookie".into(),
                "capture_fixture=present; Path=/".into(),
            )],
            page(""),
        )
    }));
    assert_pair(&fixture_capture(&fixture, "/pair").await.unwrap());
    let requests = fixture.requests.lock().unwrap();
    let navigations = requests
        .iter()
        .filter(|request| request.starts_with("GET /pair "))
        .collect::<Vec<_>>();
    assert_eq!(navigations.len(), 2);
    assert!(navigations
        .iter()
        .all(|request| !request.to_ascii_lowercase().contains("cookie:")));
}

async fn private_admission_and_redirect() {
    let target = Fixture::html(page("<p>Forbidden destination</p>"));
    for url in [
        &target.origin,
        &target.origin.replace("127.0.0.1", "localhost."),
    ] {
        let result = capture_pair(
            request(url.clone()),
            CaptureCancellation::default(),
            std::env::temp_dir().join("nostuva-native-capture-test-filter"),
        )
        .await;
        assert!(result.is_err());
        assert_eq!(target.connections(), 0);
    }
    let destination = format!("{}/forbidden", target.origin);
    let fixture = Fixture::new(Arc::new(move |_| {
        (
            302,
            vec![("Location".into(), destination.clone())],
            String::new(),
        )
    }));
    assert!(fixture_capture(&fixture, "/redirect").await.is_err());
    assert_eq!(fixture.requests.lock().unwrap().len(), 1);
    assert_eq!(target.connections(), 0);
    assert!(target.requests.lock().unwrap().is_empty());
}

async fn internal_subframes() {
    let fixture = Fixture::html(page("<iframe src='data:text/html,embedded'></iframe><iframe src='about:blank'></iframe><iframe srcdoc='<p>Embedded text</p>'></iframe>"));
    assert_pair(&fixture_capture(&fixture, "/internal-frames").await.unwrap());
}

async fn iframe_cannot_change_main_frame_scheme() {
    let fixture = Fixture::new(Arc::new(|request| {
        if request.starts_with("GET /start ") {
            (200, Vec::new(), page("<iframe src='https://example.com/' onload=\"location.href='/redirect-http'\"></iframe>"))
        } else if request.starts_with("GET /redirect-http ") {
            (
                302,
                vec![("Location".into(), "/done".into())],
                String::new(),
            )
        } else {
            (
                200,
                Vec::new(),
                page("<p>HTTP main-frame redirect completed</p>"),
            )
        }
    }));
    assert_pair(&fixture_capture(&fixture, "/start").await.unwrap());
    assert_eq!(
        fixture
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|request| request.starts_with("GET /done "))
            .count(),
        2
    );
}

async fn refuses_non_html_pages() {
    for mime in ["text/plain", "application/pdf"] {
        let fixture = Fixture::new(Arc::new(move |_| {
            (
                200,
                vec![("Content-Type".into(), mime.into())],
                "Non-HTML fixture".into(),
            )
        }));
        assert!(fixture_capture(&fixture, "/non-html").await.is_err());
    }
}

async fn private_form_navigation_fails() {
    let target = Fixture::html(page("<p>Forbidden form target</p>"));
    let html = page(&format!("<form action='{}/forbidden'><input name=value value=fixture></form><script>document.forms[0].submit()</script>", target.origin));
    let fixture = Fixture::html(html);
    assert!(fixture_capture(&fixture, "/form").await.is_err());
    assert_eq!(target.connections(), 0);
}

async fn hostile_page_and_private_resources() {
    let windows = LiveWindows::new();
    let display = gtk::gdk::Display::default().unwrap();
    let clipboard = display
        .default_seat()
        .and_then(|_| gtk::Clipboard::default(&display));
    if let Some(clipboard) = &clipboard {
        clipboard.set_text("native-capture-sentinel");
    }
    let target = Fixture::html(page("<p>Forbidden resource</p>"));
    let url = &target.origin;
    let ws = url.replacen("http:", "ws:", 1);
    let script = format!("<link rel=preconnect href='{url}'><img src='{url}/image'><video preload=auto src='{url}/video'></video><script>alert('hidden');confirm('hidden');prompt('hidden');window.onbeforeunload=()=> 'hidden';Notification.requestPermission();navigator.geolocation.getCurrentPosition(()=>{{}},()=>{{}});const attack=()=>{{window.open('https://example.com');if(navigator.clipboard)navigator.clipboard.writeText('intrusion').catch(()=>{{}});}};new MutationObserver(attack).observe(document,{{childList:true,subtree:true,attributes:true}});setInterval(()=>{{document.body.dataset.tick=Date.now();attack();}},30);fetch('{url}/fetch').catch(()=>{{}});new EventSource('{url}/events');navigator.sendBeacon('{url}/beacon','x');new WebSocket('{ws}/socket');</script>");
    let fixture = Fixture::html(page(&script));
    assert_pair(&fixture_capture(&fixture, "/hostile").await.unwrap());
    assert!(!windows.observed());
    if let Some(clipboard) = &clipboard {
        assert_eq!(
            clipboard.wait_for_text().as_deref(),
            Some("native-capture-sentinel")
        );
    } else {
        eprintln!("Clipboard unchanged: UNVERIFIED on a compositor without an input seat");
    }
    assert_eq!(target.connections(), 0);
    assert!(target.requests.lock().unwrap().is_empty());
    assert!(gtk::Window::list_toplevels()
        .iter()
        .all(|window| !window.is_visible()));
}

async fn cancellation_cleans_up_before_next_pair() {
    let cancellation = CaptureCancellation::default();
    let cancel = cancellation.clone();
    let fixture = Fixture::new(Arc::new(move |request| {
        if request.starts_with("GET /cancel ") {
            cancel.cancel();
            std::thread::sleep(Duration::from_millis(100));
        }
        (
            200,
            Vec::new(),
            page("<script>window.onbeforeunload=()=> 'hidden'</script>"),
        )
    }));
    let result = capture_fixture_origin(
        request(format!("{}/cancel", fixture.origin)),
        cancellation,
        std::env::temp_dir().join("nostuva-native-capture-test-filter"),
    )
    .await;
    assert!(result.is_err());
    assert!(fixture
        .requests
        .lock()
        .unwrap()
        .iter()
        .any(|request| request.starts_with("GET /cancel ")));
    assert!(gtk::Window::list_toplevels()
        .iter()
        .all(|window| !window.is_visible()));
    assert_pair(&fixture_capture(&fixture, "/after-cancel").await.unwrap());
}

#[test]
fn native_contract_on_active_backend() {
    let expected = std::env::var("NOSTUVA_CAPTURE_OWNED_DISPLAY")
        .expect("Use the owned native capture test display");
    gtk::init().expect("Native capture needs a real GTK runtime");
    let display = gtk::gdk::Display::default().unwrap();
    assert_eq!(display.name().as_str(), expected);
    assert!(expected.starts_with(":9") || expected.starts_with("nostuva-capture-"));
    glib::MainContext::default().block_on(async {
        pair_and_cookie_isolation().await;
        private_admission_and_redirect().await;
        internal_subframes().await;
        iframe_cannot_change_main_frame_scheme().await;
        refuses_non_html_pages().await;
        private_form_navigation_fails().await;
        hostile_page_and_private_resources().await;
        cancellation_cleans_up_before_next_pair().await;
    });
}
