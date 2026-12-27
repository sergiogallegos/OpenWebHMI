use std::net::SocketAddr;

use anyhow::Result;
use clap::Parser;
use tokio::io::{AsyncBufReadExt, BufReader};

/// Minimal Modbus TCP simulator.
#[derive(Debug, Parser)]
struct Args {
    /// Socket address to bind.
    #[arg(long, default_value = "127.0.0.1:5502")]
    bind: SocketAddr,
    /// Simulate the read-only Cell 1 assembly station on loopback.
    #[arg(long)]
    assembly: bool,
    /// Read loopback pump measurements and flags from stdin, one snapshot per line.
    #[arg(long, conflicts_with = "assembly")]
    pump: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let args = Args::parse();
    if args.pump {
        anyhow::ensure!(args.bind.ip().is_loopback(), "pump requires loopback");
        let state = sim_modbus::default_state();
        let mut lines = BufReader::new(tokio::io::stdin()).lines();
        let Some(first) = lines.next_line().await? else {
            anyhow::bail!("missing initial pump snapshot");
        };
        state.lock().await.set_pump(&first)?;
        return tokio::select! {
            result = sim_modbus::bind_and_serve(args.bind, state.clone()) => result,
            result = async {
                while let Some(frame) = lines.next_line().await? {
                    state.lock().await.set_pump(&frame)?;
                }
                Ok(())
            } => result,
        };
    }
    let state = if args.assembly {
        anyhow::ensure!(
            args.bind.ip().is_loopback(),
            "assembly requires a loopback address"
        );
        sim_modbus::assembly_state()
    } else {
        sim_modbus::default_state()
    };
    sim_modbus::bind_and_serve(args.bind, state).await
}
