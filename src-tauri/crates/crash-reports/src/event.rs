use serde::{Deserialize, Serialize};

pub const MAX_EVENT_BYTES: usize = 131_072;
pub const MAX_FRAMES: usize = 64;
pub const MAX_IMAGES: usize = 512;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub event_id: String,
    pub platform: String,
    pub level: String,
    pub environment: String,
    pub release: String,
    pub exception: Exceptions,
    pub debug_meta: DebugMeta,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exceptions {
    pub values: Vec<Exception>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exception {
    #[serde(rename = "type")]
    pub kind: String,
    pub value: String,
    pub stacktrace: Stacktrace,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stacktrace {
    pub frames: Vec<Frame>,
    pub instruction_addr_adjustment: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instruction_addr: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_addr: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filename: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lineno: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colno: Option<u32>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DebugMeta {
    pub images: Vec<Image>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Image {
    pub arch: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub code_file: String,
    pub debug_file: String,
    pub image_addr: String,
    pub image_size: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub debug_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code_id: Option<String>,
}

pub fn basename(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or_default();
    if name.is_empty()
        || name.len() > 128
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
    {
        return "module".into();
    }
    name.into()
}

pub fn architecture() -> String {
    match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86" => "x86",
        "x86_64" => "x86_64",
        "arm" => "arm",
        _ => "unknown",
    }
    .into()
}

pub fn source_file(path: &str) -> Option<String> {
    let path = path.split(['?', '#']).next()?;
    #[cfg(any(debug_assertions, feature = "test-capture"))]
    {
        let relative = path
            .strip_prefix("http://localhost:")
            .and_then(|tail| tail.split_once('/'))
            .filter(|(port, _)| port.bytes().all(|b| b.is_ascii_digit()))
            .map(|(_, path)| path)
            .unwrap_or(path);
        if relative.starts_with("src/")
            && relative.len() <= 256
            && relative
                .split('/')
                .all(|part| !part.is_empty() && part != "." && part != "..")
            && relative
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/._-+[]".contains(&b))
            && [".ts", ".js", ".svelte"]
                .iter()
                .any(|ending| relative.ends_with(ending))
        {
            return Some(relative.into());
        }
    }
    let path = path
        .strip_prefix("http://tauri.localhost/")
        .or_else(|| path.strip_prefix("https://tauri.localhost/"))
        .or_else(|| path.strip_prefix("tauri://localhost/"))
        .unwrap_or(path);
    let tail = path.strip_prefix("_app/immutable/")?;
    let (folder, name) = tail.split_once('/')?;
    if !["nodes", "chunks", "entry"].contains(&folder)
        || name.len() > 128
        || !name.ends_with(".js")
        || name.starts_with('.')
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return None;
    }
    Some(format!("_app/immutable/{folder}/{name}"))
}

fn address(text: &str) -> Option<u64> {
    if text.len() > 18 {
        return None;
    }
    u64::from_str_radix(text.strip_prefix("0x")?, 16).ok()
}

impl Event {
    pub fn new(
        kind: &str,
        environment: &str,
        release: &str,
        frames: Vec<Frame>,
        images: Vec<Image>,
    ) -> Self {
        Self {
            event_id: uuid::Uuid::new_v4().simple().to_string(),
            platform: if kind.starts_with("Webview") {
                "javascript"
            } else {
                "native"
            }
            .into(),
            level: "fatal".into(),
            environment: environment.into(),
            release: release.into(),
            exception: Exceptions {
                values: vec![Exception {
                    kind: kind.into(),
                    value: kind.into(),
                    stacktrace: Stacktrace {
                        frames,
                        instruction_addr_adjustment: "none".into(),
                    },
                }],
            },
            debug_meta: DebugMeta { images },
        }
    }

    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        let bytes = serde_json::to_vec(self).map_err(|_| "Cannot encode crash report")?;
        if bytes.len() > MAX_EVENT_BYTES {
            return Err("Crash report exceeds size limit".into());
        }
        Ok(bytes)
    }

    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_EVENT_BYTES {
            return Err("Crash report exceeds size limit".into());
        }
        let event: Self =
            serde_json::from_slice(bytes).map_err(|_| "Invalid crash report schema")?;
        event.validate()?;
        Ok(event)
    }

    fn validate(&self) -> Result<(), String> {
        let valid = self.event_id.len() == 32
            && self.event_id.bytes().all(|b| b.is_ascii_hexdigit())
            && ["dev", "release"].contains(&self.environment.as_str())
            && !self.release.is_empty()
            && self.release.len() <= 80
            && self
                .release
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-+@".contains(&b))
            && ["native", "javascript"].contains(&self.platform.as_str())
            && self.level == "fatal"
            && self.exception.values.len() == 1
            && self.debug_meta.images.len() <= MAX_IMAGES;
        if !valid {
            return Err("Invalid crash report metadata".into());
        }
        let exception = &self.exception.values[0];
        if ![
            "RustPanic",
            "NativeCrash",
            "WebviewError",
            "WebviewRejection",
            "WebviewTerminated",
        ]
        .contains(&exception.kind.as_str())
            || exception.value != exception.kind
            || exception.stacktrace.instruction_addr_adjustment != "none"
            || exception.stacktrace.frames.len() > MAX_FRAMES
        {
            return Err("Invalid crash exception".into());
        }
        for frame in &exception.stacktrace.frames {
            if frame
                .instruction_addr
                .as_ref()
                .is_some_and(|v| address(v).is_none())
                || frame
                    .image_addr
                    .as_ref()
                    .is_some_and(|v| address(v).is_none())
                || frame.package.as_ref().is_some_and(|v| basename(v) != *v)
                || frame
                    .filename
                    .as_ref()
                    .is_some_and(|v| source_file(v).as_ref() != Some(v))
            {
                return Err("Invalid crash frame".into());
            }
        }
        for image in &self.debug_meta.images {
            if !["elf", "macho", "pe"].contains(&image.kind.as_str())
                || !["arm64", "arm", "x86", "x86_64", "unknown"].contains(&image.arch.as_str())
                || basename(&image.code_file) != image.code_file
                || basename(&image.debug_file) != image.debug_file
                || address(&image.image_addr).is_none()
                || [&image.debug_id, &image.code_id].iter().any(|id| {
                    id.as_ref().is_some_and(|v| {
                        v.is_empty()
                            || v.len() > 128
                            || !v.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
                    })
                })
            {
                return Err("Invalid crash module".into());
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "ios")]
pub fn panic_event(environment: &str, release: &str) -> Event {
    let mut addresses = [std::ptr::null_mut(); MAX_FRAMES];
    let count = unsafe { libc::backtrace(addresses.as_mut_ptr(), MAX_FRAMES as libc::c_int) };
    let frames = addresses
        .iter()
        .take(count.max(0) as usize)
        .rev()
        .map(|address| Frame {
            instruction_addr: Some(format!("0x{:x}", *address as usize)),
            ..Frame::default()
        })
        .collect();
    Event::new("RustPanic", environment, release, frames, Vec::new())
}

#[cfg(not(target_os = "ios"))]
pub fn panic_event(environment: &str, release: &str) -> Event {
    let images: Vec<Image> = sentry_debug_images::debug_images()
        .iter()
        .filter_map(|image| {
            let value = serde_json::to_value(image).ok()?;
            Some(Image {
                arch: architecture(),
                kind: if cfg!(windows) {
                    "pe"
                } else if cfg!(target_os = "macos") {
                    "macho"
                } else {
                    "elf"
                }
                .into(),
                code_file: basename(value.get("name")?.as_str()?),
                debug_file: basename(
                    value
                        .get("debug_file")
                        .and_then(|v| v.as_str())
                        .unwrap_or("module"),
                ),
                image_addr: value.get("image_addr")?.as_str()?.into(),
                image_size: value.get("image_size")?.as_u64()?,
                debug_id: value.get("id").and_then(|v| v.as_str()).map(str::to_owned),
                code_id: value
                    .get("code_id")
                    .and_then(|v| v.as_str())
                    .map(str::to_owned),
            })
        })
        .take(MAX_IMAGES)
        .collect();
    let mut frames = Vec::new();
    backtrace::trace(|frame| {
        let instruction = frame.ip() as usize as u64;
        let image = images.iter().find(|image| {
            address(&image.image_addr)
                .is_some_and(|base| instruction >= base && instruction - base < image.image_size)
        });
        frames.push(Frame {
            instruction_addr: Some(format!("0x{instruction:x}")),
            image_addr: image.map(|image| image.image_addr.clone()),
            package: image.map(|image| image.code_file.clone()),
            ..Frame::default()
        });
        frames.len() < MAX_FRAMES
    });
    frames.reverse();
    Event::new("RustPanic", environment, release, frames, images)
}
