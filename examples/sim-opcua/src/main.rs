use std::net::SocketAddr;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::Parser;
use tokio::net::TcpListener;
use tokio::time::{Instant, MissedTickBehavior, interval};

/// Minimal OPC UA simulator.
#[derive(Debug, Parser)]
struct Args {
    /// Endpoint socket address for the simulator server.
    #[arg(long, default_value = "127.0.0.1:4855")]
    bind: SocketAddr,
    /// Run the read-only North Loop cooling plant on loopback.
    #[arg(long)]
    cooling: bool,
    /// Run the virtual Orbit CNC cycle on loopback.
    #[arg(long, conflicts_with = "cooling")]
    orbit: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let args = Args::parse();
    let listener = TcpListener::bind(args.bind)
        .await
        .context("bind sim-opcua")?;
    let sim = if args.orbit {
        sim_opcua::start_orbit(listener).await?
    } else if args.cooling {
        sim_opcua::start_cooling(listener).await?
    } else {
        sim_opcua::start_with_listener(listener).await?
    };
    tracing::info!(endpoint = %sim.endpoint(), namespace_index = sim.namespace_index(), "sim-opcua listening");
    if args.cooling || args.orbit {
        let start = Instant::now();
        let mut ticks = interval(Duration::from_millis(250));
        ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let shutdown = tokio::signal::ctrl_c();
        tokio::pin!(shutdown);
        loop {
            tokio::select! {
                result = &mut shutdown => {
                    result?;
                    break;
                }
                _ = ticks.tick() => if args.orbit {
                    sim.update_orbit(start.elapsed().as_millis().try_into()?)?;
                } else {
                    sim.update_cooling(start.elapsed().as_secs_f64())?;
                },
            }
        }
    } else {
        tokio::signal::ctrl_c().await?;
    }
    sim.stop_and_wait().await?;
    Ok(())
}
