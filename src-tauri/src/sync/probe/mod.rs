#[cfg(target_os = "android")]
mod android;
mod args;
mod corrupt;
mod identity;
mod library;
mod output;
mod report;
mod resolve;
mod run;
mod seed;
mod sessions;
mod vault;
mod verify;

use args::Args;
use serde_json::Value;

#[cfg(target_os = "android")]
pub use android::take_over_startup;

pub fn main() {
    let args = Args::from_env();
    match tauri::async_runtime::block_on(dispatch(&args)) {
        Ok(result) => println!("{result}"),
        Err(message) => {
            eprintln!("sync_probe: {message}");
            std::process::exit(2);
        }
    }
}

async fn dispatch(args: &Args) -> Result<Value, String> {
    match args.command.as_str() {
        "seed" => seed::run(args).await,
        "edit" => library::edit(args).await,
        "delete" => library::delete(args).await,
        "tag" => library::tag(args).await,
        "lock-tag" => library::lock_tag(args).await,
        "report" => report::run(args).await,
        "resolve" => resolve::run(args).await,
        "corrupt" => corrupt::run(args).await,
        "verify" => verify::run(args).await,
        "protect" => vault::protect(args).await,
        "vault-create" => vault::create(args).await,
        "vault-edit" => vault::edit(args).await,
        "vault-delete" => vault::delete(args).await,
        "vault-resolve" => vault::resolve(args).await,
        "vault-state" => vault::state(args).await,
        "run" => run::run(args).await,
        other => Err(format!("unknown command {other:?}")),
    }
}
