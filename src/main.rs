use redis_lite::{Config, Server, serve};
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
    init_tracing();

    let address = std::env::args().nth(1).expect("Usage: ADDRESS:PORT");
    let runtime = Runtime::new().expect("Failed to create async runtime");
    let server = Server::init(Config::from_file(CONFIG_PATH)?)?;

    runtime.block_on(async {
        let listener = TcpListener::bind(address).await?;
        serve(listener, server).await?;

        Ok::<(), anyhow::Error>(())
    })
}

pub fn init_tracing() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .try_init();
}
