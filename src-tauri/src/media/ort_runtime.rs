use ort::environment::{Environment, EnvironmentBuilder};
use ort::session::builder::{AutoDevicePolicy, GraphOptimizationLevel, SessionBuilder};
use ort::session::Session;
use std::sync::OnceLock;

#[cfg(target_os = "android")]
const INTRA_THREADS: usize = 4;

static ORT_ENVIRONMENT: OnceLock<Result<Environment, String>> = OnceLock::new();

pub fn environment() -> Result<&'static Environment, String> {
    ORT_ENVIRONMENT
        .get_or_init(|| {
            let environment = environment_builder()?.build().map_err(|error| {
                format!("Failed to initialize ONNX Runtime environment: {error}")
            })?;
            log::info!("ONNX Runtime initialized");
            Ok(environment)
        })
        .as_ref()
        .map_err(Clone::clone)
}

pub fn session_builder() -> Result<SessionBuilder, String> {
    let builder = Session::builder(environment()?)
        .map_err(|e| format!("Failed to create session builder: {}", e))?
        .with_auto_device(AutoDevicePolicy::PreferCPU)
        .map_err(|e| format!("Failed to set device policy: {}", e))?
        .with_optimization_level(GraphOptimizationLevel::Level3)
        .map_err(|e| format!("Failed to set optimization level: {}", e))?
        .with_execution_providers([ort::ep::CPU::default()
            .with_arena_allocator(true)
            .build()
            .error_on_failure()])
        .map_err(|e| format!("Failed to select the CPU execution provider: {}", e))?;
    #[cfg(target_os = "android")]
    let builder = builder
        .with_intra_threads(INTRA_THREADS)
        .map_err(|e| format!("Failed to set thread count: {}", e))?;
    Ok(builder)
}

#[cfg(any(target_os = "android", test))]
fn load_runtime_library(path: &str) -> Result<EnvironmentBuilder, String> {
    ort::init_from(path)
        .map_err(|error| format!("Failed to load ONNX Runtime library {path}: {error}"))
}

#[cfg(target_os = "android")]
fn environment_builder() -> Result<EnvironmentBuilder, String> {
    load_runtime_library("libonnxruntime.so")
}

#[cfg(not(target_os = "android"))]
fn environment_builder() -> Result<EnvironmentBuilder, String> {
    Ok(ort::init())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_runtime_returns_a_loader_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("missing-onnxruntime.so");
        let error = load_runtime_library(path.to_str().unwrap())
            .err()
            .expect("a missing library must not load");
        assert!(error.contains("Failed to load ONNX Runtime library"));
        assert!(error.contains("missing-onnxruntime.so"));
    }
}
