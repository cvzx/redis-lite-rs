use rust_server_rs::{Config, Server, serve};
use tokio::net::TcpListener;
use tokio::runtime::Runtime;

const CONFIG_PATH: &str = "config.toml";

fn main() {
    if let Err(err) = run() {
        eprintln!("Server error: {:#}", err);
        std::process::exit(1);
    }
}

fn run() -> anyhow::Result<()> {
    let address = std::env::args().nth(1).expect("Usage: ADDRESS:PORT");
    let runtime = Runtime::new().expect("Failed to create async runtime");
    let server = Server::init(Config::from_file(CONFIG_PATH)?)?;

    runtime.block_on(async {
        let listener = TcpListener::bind(address).await?;
        serve(listener, server).await?;

        Ok::<(), anyhow::Error>(())
    })
}
