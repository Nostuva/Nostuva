mod event;
#[cfg(any(target_os = "linux", target_os = "macos", windows))]
mod native;
#[cfg(test)]
mod tests;

pub use event::{source_file, Event, Frame};
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const MAX_QUEUED: usize = 20;

fn client_builder() -> reqwest::ClientBuilder {
    let builder = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10));
    #[cfg(target_os = "android")]
    let builder = builder.tls_certs_only(
        webpki_root_certs::TLS_SERVER_ROOT_CERTS
            .iter()
            .filter_map(|root| reqwest::Certificate::from_der(root.as_ref()).ok())
            .collect::<Vec<_>>(),
    );
    builder
}

fn private_directory(path: &Path) -> std::io::Result<()> {
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn persist_consent(root: &Path, enabled: bool) -> Result<(), String> {
    let staging = root.join("consent.tmp");
    if staging.exists() {
        fs::remove_file(&staging).map_err(|_| "Cannot replace consent staging file")?;
    }
    write_private(&staging, if enabled { b"true" } else { b"false" })
        .map_err(|_| "Cannot save crash reporting consent")?;
    #[cfg(windows)]
    if root.join("consent").exists() {
        fs::remove_file(root.join("consent"))
            .map_err(|_| "Cannot replace crash reporting consent")?;
    }
    fs::rename(staging, root.join("consent"))
        .map_err(|_| "Cannot commit crash reporting consent")?;
    Ok(())
}

pub fn consent(root: &Path) -> bool {
    fs::read(root.join("consent")).is_ok_and(|bytes| bytes == b"true")
}

fn queue_paths(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let path = root.join("queue");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let mut paths = Vec::new();
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            paths.push(entry.path());
        }
    }
    paths.sort();
    Ok(paths)
}

fn purge_reports(root: &Path) -> Result<(), String> {
    for name in ["queue", "dumps"] {
        let path = root.join(name);
        if path.exists() {
            fs::remove_dir_all(path).map_err(|_| "Cannot delete local crash reports")?;
        }
    }
    Ok(())
}

fn enqueue(root: &Path, event: &Event) -> Result<(), String> {
    let bytes = event.bytes()?;
    if !consent(root) {
        return Ok(());
    }
    private_directory(&root.join("queue")).map_err(|_| "Cannot create crash queue")?;
    let paths = queue_paths(root).map_err(|_| "Cannot read crash queue")?;
    for path in paths
        .iter()
        .take(paths.len().saturating_sub(MAX_QUEUED - 1))
    {
        fs::remove_file(path).map_err(|_| "Cannot bound crash queue")?;
    }
    write_private(
        &root.join("queue").join(format!("{}.json", event.event_id)),
        &bytes,
    )
    .map_err(|_| "Cannot queue crash report".into())
}

fn read_next_event(root: &Path) -> Option<(PathBuf, Vec<u8>)> {
    #[cfg(feature = "test-capture")]
    if std::env::var_os("NOSTUVA_CRASH_TEST_PAUSE_SEND").is_some() {
        return None;
    }
    let path = queue_paths(root).ok()?.into_iter().next()?;
    let mut bytes = Vec::new();
    let read = fs::File::open(&path).and_then(|file| {
        file.take(event::MAX_EVENT_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
    });
    if read.is_err() || Event::parse(&bytes).is_err() {
        let _ = fs::remove_file(path);
        return None;
    }
    #[cfg(feature = "test-capture")]
    {
        let directory = root.join("sent");
        let _ = private_directory(&directory);
        if let Some(name) = path.file_name() {
            let _ = write_private(&directory.join(name), &bytes);
        }
    }
    Some((path, bytes))
}

struct Inner {
    root: PathBuf,
    enabled: bool,
    environment: String,
    release: String,
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    native: Option<native::Capture>,
}

pub struct Reporter {
    inner: Arc<Mutex<Inner>>,
    worker: Option<(Arc<AtomicBool>, std::thread::JoinHandle<()>)>,
    endpoint: String,
}

#[derive(Clone)]
pub struct PanicCapture(Arc<Mutex<Inner>>);

impl PanicCapture {
    pub fn capture(&self) {
        if let Ok(inner) = self.0.try_lock() {
            if inner.enabled {
                let event = event::panic_event(&inner.environment, &inner.release);
                let _ = enqueue(&inner.root, &event);
            }
        }
    }
}

impl Reporter {
    pub fn open(
        root: PathBuf,
        dsn: &str,
        environment: &str,
        release: &str,
    ) -> Result<Self, String> {
        private_directory(&root).map_err(|_| "Cannot create crash report directory")?;
        let enabled = consent(&root);
        let endpoint = store_endpoint(dsn)?;
        let mut reporter = Self {
            inner: Arc::new(Mutex::new(Inner {
                root,
                enabled: false,
                environment: environment.into(),
                release: release.into(),
                #[cfg(any(target_os = "linux", target_os = "macos", windows))]
                native: None,
            })),
            worker: None,
            endpoint,
        };
        reporter.set_enabled(enabled)?;
        Ok(reporter)
    }

    pub fn enabled(&self) -> bool {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).enabled
    }

    pub fn panic_capture(&self) -> PanicCapture {
        PanicCapture(self.inner.clone())
    }

    pub fn set_enabled(&mut self, enabled: bool) -> Result<(), String> {
        self.stop_worker();
        {
            let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if !enabled {
                inner.enabled = false;
                #[cfg(any(target_os = "linux", target_os = "macos", windows))]
                {
                    inner.native = None;
                }
                persist_consent(&inner.root, false)?;
                purge_reports(&inner.root)?;
            } else {
                persist_consent(&inner.root, true)?;
                #[cfg(any(target_os = "linux", target_os = "macos", windows))]
                if inner.native.is_none() {
                    match native::Capture::start(&inner.root, &inner.environment, &inner.release) {
                        Ok(capture) => inner.native = Some(capture),
                        Err(error) => {
                            persist_consent(&inner.root, false)?;
                            return Err(error);
                        }
                    }
                }
                inner.enabled = true;
            }
        }
        if enabled {
            self.start_worker();
        }
        Ok(())
    }

    pub fn webview(&self, kind: &str, frames: Vec<Frame>) -> Result<(), String> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !inner.enabled {
            return Ok(());
        }
        if !["WebviewError", "WebviewRejection", "WebviewTerminated"].contains(&kind) {
            return Err("Invalid webview failure kind".into());
        }
        enqueue(
            &inner.root,
            &Event::new(kind, &inner.environment, &inner.release, frames, Vec::new()),
        )
    }

    fn stop_worker(&mut self) {
        if let Some((stop, worker)) = self.worker.take() {
            stop.store(true, Ordering::Release);
            worker.thread().unpark();
            let _ = worker.join();
        }
    }

    fn start_worker(&mut self) {
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let inner = self.inner.clone();
        let endpoint = self.endpoint.clone();
        self.worker = Some((
            stop,
            std::thread::spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(_) => return,
                };
                let _ = rustls::crypto::ring::default_provider().install_default();
                let _runtime_context = runtime.enter();
                let client = match client_builder().build() {
                    Ok(client) => client,
                    Err(_) => return,
                };
                while !worker_stop.load(Ordering::Acquire) {
                    let pending = {
                        let state = inner.lock().unwrap_or_else(|e| e.into_inner());
                        if !state.enabled || !consent(&state.root) {
                            break;
                        }
                        read_next_event(&state.root)
                    };
                    if worker_stop.load(Ordering::Acquire) {
                        break;
                    }
                    if let Some((path, bytes)) = pending {
                        let response = runtime.block_on(
                            client
                                .post(&endpoint)
                                .header("Content-Type", "application/json")
                                .body(bytes)
                                .send(),
                        );
                        #[cfg(feature = "test-capture")]
                        {
                            let state = inner.lock().unwrap_or_else(|e| e.into_inner());
                            let directory = state.root.join("sent-status");
                            let _ = private_directory(&directory);
                            let status = match &response {
                                Ok(response) => {
                                    serde_json::json!({"status": response.status().as_u16()})
                                }
                                Err(error) => {
                                    serde_json::json!({"timeout": error.is_timeout(), "connect": error.is_connect(), "cause": std::error::Error::source(error).map(|cause| cause.to_string())})
                                }
                            };
                            if let Some(name) = path.file_name() {
                                let _ = fs::remove_file(directory.join(name));
                                let _ = write_private(
                                    &directory.join(name),
                                    &serde_json::to_vec(&status).unwrap(),
                                );
                            }
                        }
                        if response.is_ok_and(|response| {
                            response.status().is_success()
                                || (response.status().is_client_error()
                                    && response.status().as_u16() != 429)
                        }) {
                            let _state = inner.lock().unwrap_or_else(|e| e.into_inner());
                            let _ = fs::remove_file(path);
                        }
                    }
                    std::thread::park_timeout(Duration::from_secs(5));
                }
            }),
        ));
    }
}

impl Drop for Reporter {
    fn drop(&mut self) {
        self.stop_worker();
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        {
            self.inner.lock().unwrap_or_else(|e| e.into_inner()).native = None;
        }
    }
}

fn store_endpoint(dsn: &str) -> Result<String, String> {
    let url = reqwest::Url::parse(dsn).map_err(|_| "Invalid crash reporting DSN")?;
    if url.scheme() != "https"
        || url.host_str() != Some("crash.nostuva.com")
        || url.port().is_some()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err("Crash reporting destination is not allowed".into());
    }
    let project = url.path().trim_start_matches('/');
    let key = url.username();
    if project.is_empty()
        || !project.bytes().all(|b| b.is_ascii_digit())
        || key.len() != 32
        || !key.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("Invalid crash reporting project key".into());
    }
    Ok(format!(
        "https://crash.nostuva.com/api/{project}/store/?sentry_version=7&sentry_key={key}"
    ))
}

pub fn reporter_process() -> Option<i32> {
    #[cfg(any(target_os = "linux", target_os = "macos", windows))]
    {
        return native::reporter_process();
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        None
    }
}
