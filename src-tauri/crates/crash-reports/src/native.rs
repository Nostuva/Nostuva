use super::{consent, enqueue, private_directory};
use crate::event::{basename, Event, Frame, Image, MAX_FRAMES, MAX_IMAGES};
use minidump::{Minidump, MinidumpModuleList, MinidumpSystemInfo, Module};
use minidump_unwind::symbols::debuginfo::DebugInfoSymbolProvider;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

fn socket_name(name: &Path) -> minidumper::SocketName<'_> {
    #[cfg(target_os = "linux")]
    {
        minidumper::SocketName::Abstract(name.file_name().unwrap().to_str().unwrap())
    }
    #[cfg(not(target_os = "linux"))]
    {
        minidumper::SocketName::Path(name)
    }
}

pub struct Capture {
    handler: Option<crash_handler::CrashHandler>,
    child: Child,
    stop: Arc<AtomicBool>,
    heartbeat: Option<std::thread::JoinHandle<()>>,
    socket: PathBuf,
}

impl Capture {
    pub fn start(root: &Path, environment: &str, release: &str) -> Result<Self, String> {
        private_directory(&root.join("dumps")).map_err(|_| "Cannot create local dump directory")?;
        let socket = std::env::temp_dir().join(format!("nk-{}", uuid::Uuid::new_v4().simple()));
        let mut command = Command::new(
            std::env::current_exe().map_err(|_| "Cannot find crash reporter executable")?,
        );
        command
            .args(["--nostuva-crash-reporter"])
            .arg(root)
            .arg(&socket)
            .arg(environment)
            .arg(release)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let mut child = command
            .spawn()
            .map_err(|_| "Cannot start local crash reporter")?;
        let mut connected = None;
        for _ in 0..100 {
            if let Ok(client) = minidumper::Client::with_name(socket_name(&socket)) {
                connected = Some(Arc::new(client));
                break;
            }
            if child.try_wait().ok().flatten().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let Some(client) = connected else {
            let _ = child.kill();
            let _ = child.wait();
            let _ = fs::remove_file(&socket);
            return Err("Cannot connect to local crash reporter".into());
        };
        let crash_client = client.clone();
        let handler = crash_handler::CrashHandler::attach(unsafe {
            crash_handler::make_crash_event(move |context: &crash_handler::CrashContext| {
                crash_handler::CrashEventResult::Handled(crash_client.request_dump(context).is_ok())
            })
        });
        let handler = match handler {
            Ok(handler) => handler,
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_file(&socket);
                return Err("Cannot install native crash handler".into());
            }
        };
        #[cfg(target_os = "linux")]
        handler.set_ptracer(Some(child.id()));
        let stop = Arc::new(AtomicBool::new(false));
        let heartbeat_stop = stop.clone();
        let heartbeat = std::thread::spawn(move || {
            while !heartbeat_stop.load(Ordering::Acquire) {
                if client.ping().is_err() {
                    break;
                }
                std::thread::park_timeout(Duration::from_secs(2));
            }
        });
        Ok(Self {
            handler: Some(handler),
            child,
            stop,
            heartbeat: Some(heartbeat),
            socket,
        })
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.handler = None;
        self.stop.store(true, Ordering::Release);
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(thread) = self.heartbeat.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
        let _ = fs::remove_file(&self.socket);
    }
}

struct Handler {
    root: PathBuf,
    environment: String,
    release: String,
}

impl minidumper::ServerHandler for Handler {
    fn create_minidump_file(&self) -> std::io::Result<(File, PathBuf)> {
        if !consent(&self.root) {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        let directory = self.root.join("dumps");
        let mut paths: Vec<_> = fs::read_dir(&directory)?
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
            .map(|entry| entry.path())
            .collect();
        paths.sort();
        for path in paths.iter().take(paths.len().saturating_sub(2)) {
            fs::remove_file(path)?;
        }
        let path = directory.join(format!("{}.dmp", uuid::Uuid::new_v4().simple()));
        let mut options = OpenOptions::new();
        options.write(true).read(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        Ok((options.open(&path)?, path))
    }

    fn on_minidump_created(
        &self,
        result: Result<minidumper::MinidumpBinary, minidumper::Error>,
    ) -> minidumper::LoopAction {
        if let Ok(dump) = result {
            if dump.file.sync_all().is_ok()
                && dump
                    .file
                    .metadata()
                    .is_ok_and(|metadata| metadata.len() <= 64 * 1024 * 1024)
                && consent(&self.root)
            {
                if let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    if let Ok(event) =
                        runtime.block_on(project(&dump.path, &self.environment, &self.release))
                    {
                        let _ = enqueue(&self.root, &event);
                    }
                }
            }
        }
        minidumper::LoopAction::Exit
    }

    fn on_message(&self, _: u32, _: Vec<u8>) {}
    fn on_client_disconnected(&self, _: usize) -> minidumper::LoopAction {
        minidumper::LoopAction::Exit
    }
}

async fn project(path: &Path, environment: &str, release: &str) -> Result<Event, String> {
    let dump = Minidump::read_path(path).map_err(|_| "Cannot read local crash dump")?;
    let system = dump
        .get_stream::<MinidumpSystemInfo>()
        .map_err(|_| "Missing crash system information")?;
    let modules = dump
        .get_stream::<MinidumpModuleList>()
        .map_err(|_| "Missing crash modules")?;
    let provider = DebugInfoSymbolProvider::new(&system, &modules).await;
    let state = minidump_processor::process_minidump(&dump, &provider)
        .await
        .map_err(|_| "Cannot unwind local crash")?;
    let thread = state
        .requesting_thread
        .and_then(|index| state.threads.get(index))
        .ok_or("Missing crashing thread")?;
    let mut frames: Vec<_> = thread
        .frames
        .iter()
        .take(MAX_FRAMES)
        .map(|frame| Frame {
            instruction_addr: Some(format!("0x{:x}", frame.instruction)),
            image_addr: frame
                .module
                .as_ref()
                .map(|module| format!("0x{:x}", module.base_address())),
            package: frame
                .module
                .as_ref()
                .map(|module| basename(&module.code_file())),
            ..Frame::default()
        })
        .collect();
    frames.reverse();
    let images = modules
        .iter()
        .take(MAX_IMAGES)
        .map(|module| Image {
            arch: crate::event::architecture(),
            kind: if cfg!(windows) {
                "pe"
            } else if cfg!(target_os = "macos") {
                "macho"
            } else {
                "elf"
            }
            .into(),
            code_file: basename(&module.code_file()),
            debug_file: basename(
                module
                    .debug_file()
                    .as_deref()
                    .unwrap_or(&module.code_file()),
            ),
            image_addr: format!("0x{:x}", module.base_address()),
            image_size: module.size(),
            debug_id: module.debug_identifier().map(|id| id.to_string()),
            code_id: module.code_identifier().map(|id| id.to_string()),
        })
        .collect();
    let event = Event::new("NativeCrash", environment, release, frames, images);
    event.bytes()?;
    Ok(event)
}

pub fn reporter_process() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(std::ffi::OsStr::new("--nostuva-crash-reporter")) {
        return None;
    }
    let mut run = || -> Result<(), String> {
        let root = PathBuf::from(args.next().ok_or("Missing crash directory")?);
        let socket = PathBuf::from(args.next().ok_or("Missing crash socket")?);
        let environment = args
            .next()
            .and_then(|s| s.into_string().ok())
            .ok_or("Missing crash environment")?;
        let release = args
            .next()
            .and_then(|s| s.into_string().ok())
            .ok_or("Missing crash release")?;
        if !consent(&root) {
            return Ok(());
        }
        let mut server = minidumper::Server::with_name(socket_name(&socket))
            .map_err(|_| "Cannot open crash socket")?;
        server
            .run(
                Box::new(Handler {
                    root,
                    environment,
                    release,
                }),
                &AtomicBool::new(false),
                Some(Duration::from_secs(10)),
            )
            .map_err(|_| "Crash reporter stopped unexpectedly")?;
        Ok(())
    };
    Some(if run().is_ok() { 0 } else { 1 })
}
