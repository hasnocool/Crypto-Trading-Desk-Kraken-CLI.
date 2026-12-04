#![forbid(unsafe_code)]

//! Local operator CLI. Market commands use Kraken's unauthenticated public API.
//! No authenticated/account endpoint or live execution command is exposed.

use std::io::{Error, ErrorKind};
use std::process::ExitCode;
use std::str::FromStr;

use kraken_public::{KrakenPublicClient, OhlcInterval, fetch_instrument_catalogue};
use trading_domain::ExecutionMode;

#[tokio::main]
async fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(1)
        }
    }
}

async fn run(args: Vec<String>) -> Result<(), Box<dyn std::error::Error>> {
    match args.first().map(String::as_str) {
        Some("version") => println!("desk {}", env!("CARGO_PKG_VERSION")),
        Some("mode") => {
            println!("mode: {:?}", ExecutionMode::Research);
            println!("market data: public Kraken endpoints only");
            println!("authenticated routes: not configured");
            println!("live trading: unavailable in this build");
        }
        Some("doctor") => {
            println!("Kraken AI Trading Desk");
            println!("runtime mode: research");
            println!("public market data: available without credentials");
            println!("authenticated routes: not configured");
            println!("agent orchestration: disabled");
            println!("order execution: not implemented");
        }
        Some("market") => market_command(&args[1..]).await?,
        Some("help") | None => print_help(),
        Some(other) => {
            return Err(
                Error::new(ErrorKind::InvalidInput, format!("unknown command: {other}")).into(),
            );
        }
    }
    Ok(())
}

async fn market_command(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let client = KrakenPublicClient::new()?;
    match args.first().map(String::as_str) {
        Some("instruments") => {
            let instruments = fetch_instrument_catalogue().await?;
            let online = instruments
                .iter()
                .filter(|pair| pair.status.as_deref() == Some("online"))
                .collect::<Vec<_>>();
            for pair in &online {
                println!(
                    "{:12} {}/{}",
                    pair.symbol, pair.base_asset, pair.quote_asset
                );
            }
            println!("{} online Kraken Spot v2 instruments", online.len());
        }
        Some("pairs") => {
            let pairs = client.asset_pairs().await?;
            let online = pairs
                .iter()
                .filter(|pair| pair.status.as_deref() == Some("online"))
                .collect::<Vec<_>>();
            for pair in &online {
                let rest_name = pair.alt_name.as_deref().unwrap_or(&pair.pair_key);
                let ws_alias = pair.websocket_name.as_deref().unwrap_or("n/a");
                println!(
                    "REST {rest_name:12} ws-alias {ws_alias:12} {}",
                    pair.status.as_deref().unwrap_or("unknown")
                );
            }
            println!("{} online public REST spot pairs", online.len());
        }
        Some("ticker") => {
            let pair = args.get(1).ok_or_else(|| {
                Error::new(ErrorKind::InvalidInput, "usage: desk market ticker XBTUSD")
            })?;
            let ticker = client.ticker(pair).await?;
            println!("pair: {}", ticker.pair_key);
            println!("bid: {}", ticker.bid);
            println!("ask: {}", ticker.ask);
            println!("last: {}", ticker.last);
            println!("volume_24h: {}", ticker.volume_24h);
            println!("high_24h: {}", ticker.high_24h);
            println!("low_24h: {}", ticker.low_24h);
            println!("received_at_ms: {}", ticker.received_at_ms);
        }
        Some("ohlc") => {
            let pair = args.get(1).ok_or_else(|| {
                Error::new(ErrorKind::InvalidInput, "usage: desk market ohlc XBTUSD 60")
            })?;
            let raw_interval = args.get(2).ok_or_else(|| {
                Error::new(ErrorKind::InvalidInput, "usage: desk market ohlc XBTUSD 60")
            })?;
            let interval = OhlcInterval::from_str(raw_interval)
                .map_err(|error| Error::new(ErrorKind::InvalidInput, error))?;
            let result = client.ohlc(pair, interval).await?;
            println!("pair: {}", result.pair_key);
            println!("candles: {}", result.candles.len());
            println!(
                "cursor: {}",
                result.last_cursor.as_deref().unwrap_or("unavailable")
            );
            if let Some(last) = result.candles.last() {
                println!("latest candle open time: {}", last.open_time_seconds);
                println!(
                    "latest candle is current/incomplete: {}",
                    last.is_current_interval
                );
                println!("latest close: {}", last.close);
            }
        }
        Some("depth") => {
            let pair = args.get(1).ok_or_else(|| {
                Error::new(
                    ErrorKind::InvalidInput,
                    "usage: desk market depth XBTUSD [count]",
                )
            })?;
            let depth = args
                .get(2)
                .map(|value| value.parse::<u16>())
                .transpose()?
                .unwrap_or(10);
            let book = client.order_book(pair, depth).await?;
            println!("pair: {}", book.pair_key);
            println!("bids: {}", book.bids.len());
            println!("asks: {}", book.asks.len());
            if let Some(best_bid) = book.bids.first() {
                println!("best_bid: {} @ {}", best_bid.price, best_bid.quantity);
            }
            if let Some(best_ask) = book.asks.first() {
                println!("best_ask: {} @ {}", best_ask.price, best_ask.quantity);
            }
        }
        _ => {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                "usage: desk market <instruments|pairs|ticker|ohlc|depth> ...",
            )
            .into());
        }
    }
    Ok(())
}

fn print_help() {
    println!("desk — Kraken AI Trading Desk");
    println!("Usage:");
    println!("  desk help");
    println!("  desk version");
    println!("  desk mode");
    println!("  desk doctor");
    println!("  desk market instruments");
    println!("  desk market pairs");
    println!("  desk market ticker XBTUSD");
    println!("  desk market ohlc XBTUSD 60");
    println!("  desk market depth XBTUSD 10");
    println!("All market commands use the unauthenticated public Kraken Spot API.");
    println!("No authenticated route or live trading command exists in this build.");
}
