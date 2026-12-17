#![forbid(unsafe_code)]
use std::{env, net::SocketAddr, path::PathBuf, time::Duration};
use ui_emergent::{contract::Viewer, Config};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let addr: SocketAddr = env::var("UI_EMERGENT_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:7795".into())
        .parse()?;
    if !addr.ip().is_loopback() {
        return Err("UI_EMERGENT_ADDR must be loopback".into());
    }
    let home = PathBuf::from(env::var_os("HOME").ok_or("no HOME")?);
    let cfg = Config {
        home,
        viewer: Viewer::configured()?,
        live: true,
        interval: Duration::from_secs(4),
        checkpoint: env::current_dir()?.join(".cell/checkpoint.json"),
    };
    let listener = tokio::net::TcpListener::bind(addr).await?;
    ui_emergent::serve(listener, cfg).await?;
    Ok(())
}
