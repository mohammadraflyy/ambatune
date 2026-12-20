//! The standalone server, for development and the 0.x client; Ambatune 2 runs `server::serve` in
//! its own process.

#[tokio::main]
async fn main() {
    let data_dir = std::env::var("AMBATUNE_DATA_DIR").unwrap_or_else(|_| ".".to_string());
    std::fs::create_dir_all(&data_dir).expect("create AMBATUNE_DATA_DIR");
    let port: u16 = std::env::var("AMBATUNE_PORT")
        .map_or(Ok(7878), |p| p.parse())
        .expect("AMBATUNE_PORT must be a port number");
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .unwrap_or_else(|e| panic!("bind 127.0.0.1:{port}: {e}"));
    let config = server::Config {
        data_dir: data_dir.into(),
        ytdlp: std::env::var("AMBATUNE_YTDLP").ok(),
        js_runtime: std::env::var("AMBATUNE_JS_RUNTIME").unwrap_or_else(|_| "node".to_string()),
    };
    if let Err(e) = server::serve(listener, config).await {
        panic!("{e}");
    }
}
