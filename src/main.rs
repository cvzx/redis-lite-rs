use rust_server_rs::{serve, Server};
use tokio::{net::TcpListener, runtime::Runtime, task::JoinHandle};

fn main() {
    if let Err(err) = run() {
        eprintln!("Server error: {:#}", err);
        std::process::exit(1);
    }
}

fn run() -> anyhow::Result<()> {
    let address = std::env::args().nth(1).expect("Usage: ADDRESS:PORT");
    let runtime = Runtime::new().expect("Failed to create async runtime");
    let server = Server::init();

    runtime.block_on(async {
        let listener = TcpListener::bind(address).await?;
        serve(listener, server).await?;

        Ok::<(), anyhow::Error>(())
    })
}
