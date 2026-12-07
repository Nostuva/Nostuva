use std::error::Error;

fn main() {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let _runtime_context = runtime.enter();
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .unwrap();
    match runtime.block_on(client.get("https://crash.nostuva.com/_health/").send()) {
        Ok(response) => println!("health HTTP {}", response.status()),
        Err(error) => {
            println!(
                "health failed: timeout={} connect={}",
                error.is_timeout(),
                error.is_connect()
            );
            let mut source = error.source();
            while let Some(error) = source {
                println!("cause: {error}");
                source = error.source();
            }
            std::process::exit(1);
        }
    }
}
