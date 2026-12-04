#![forbid(unsafe_code)]

//! Local operator CLI. Market commands use Kraken's unauthenticated public API.
//! No authenticated/account endpoint or live execution command is exposed.

use std::io::{Error, ErrorKind};
use std::process::ExitCode;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use kraken_public::{KrakenPublicClient, OhlcInterval, fetch_instrument_catalogue};
use trading_analytics::OhlcvBar;
use trading_domain::{ExecutionMode, InstrumentId, Venue};
use trading_strategy::{BaselineStrategy, StrategyConfig, StrategyError, evaluate_baseline};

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
        Some("analyze") => {
            let pair = args.get(1).ok_or_else(|| {
                Error::new(
                    ErrorKind::InvalidInput,
                    "usage: desk market analyze BTC/USD 60",
                )
            })?;
            let raw_interval = args.get(2).ok_or_else(|| {
                Error::new(
                    ErrorKind::InvalidInput,
                    "usage: desk market analyze BTC/USD 60",
                )
            })?;
            market_analyze(&client, pair, raw_interval).await?;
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
                "usage: desk market <instruments|pairs|ticker|analyze|ohlc|depth> ...",
            )
            .into());
        }
    }
    Ok(())
}

async fn market_analyze(
    client: &KrakenPublicClient,
    pair: &str,
    raw_interval: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let interval = OhlcInterval::from_str(raw_interval)
        .map_err(|message| Error::new(ErrorKind::InvalidInput, message))?;
    let (base, quote) = pair.split_once('/').ok_or_else(|| {
        Error::new(
            ErrorKind::InvalidInput,
            "analysis symbol must use BASE/QUOTE, for example BTC/USD",
        )
    })?;
    if base.is_empty() || quote.is_empty() || quote.contains('/') {
        return Err(Error::new(ErrorKind::InvalidInput, "invalid BASE/QUOTE symbol").into());
    }

    let base = base.trim().to_ascii_uppercase();
    let quote = quote.trim().to_ascii_uppercase();
    let symbol = format!("{base}/{quote}");

    // One fresh public ticker plus completed public OHLC candles. Both calls
    // use the same shared rate limiter and no authenticated route.
    // Fetch completed candles first, then take the ticker snapshot. This
    // prevents a candle closing between the two calls from appearing newer
    // than the snapshot that will anchor the strategy candidate.
    let ohlc = client.ohlc(&symbol, interval).await?;
    let ticker = client.ticker(&symbol).await?;
    let interval_seconds = i64::from(interval.minutes())
        .checked_mul(60)
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "interval overflow"))?;

    let bars = ohlc
        .candles
        .iter()
        .filter(|candle| !candle.is_current_interval)
        .map(|candle| {
            let close_seconds = candle
                .open_time_seconds
                .checked_add(interval_seconds)
                .ok_or_else(|| {
                    Error::new(ErrorKind::InvalidData, "candle close timestamp overflow")
                })?;
            let timestamp_ms = close_seconds
                .checked_mul(1_000)
                .ok_or_else(|| Error::new(ErrorKind::InvalidData, "candle timestamp overflow"))?;
            OhlcvBar::new(
                timestamp_ms,
                candle.open,
                candle.high,
                candle.low,
                candle.close,
                candle.volume,
            )
            .map_err(|error| {
                Error::new(
                    ErrorKind::InvalidData,
                    format!("invalid OHLCV candle: {error:?}"),
                )
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    let instrument = InstrumentId::new(Venue::Kraken, symbol.clone(), base, quote)
        .map_err(|_| Error::new(ErrorKind::InvalidInput, "invalid Kraken instrument symbol"))?;
    let snapshot_id = format!(
        "kraken-public-ticker:{}:{}",
        ticker.pair_key, ticker.received_at_ms
    );
    let snapshot = ticker.to_market_snapshot(instrument, snapshot_id);
    snapshot.validate().map_err(|error| {
        Error::new(
            ErrorKind::InvalidData,
            format!("invalid market snapshot: {error:?}"),
        )
    })?;

    let now_ms = i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::new(ErrorKind::InvalidData, "system clock is before Unix epoch"))?
            .as_millis(),
    )
    .map_err(|_| Error::new(ErrorKind::InvalidData, "system clock timestamp overflow"))?;
    let config = StrategyConfig {
        bar_interval_ms: interval_seconds
            .checked_mul(1_000)
            .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "interval milliseconds overflow"))?,
        ..StrategyConfig::default()
    };

    println!("Market analysis: {symbol} / {}m", interval.minutes());
    println!("source: Kraken public REST only");
    println!("REST pair: {}", ticker.pair_key);
    println!("snapshot: {}", snapshot.snapshot_id);
    println!("ticker receive time (UTC ms): {now_ms}");
    println!("completed OHLCV bars: {}", bars.len());
    println!("last price: {}", ticker.last);
    println!();

    for strategy in BaselineStrategy::ALL {
        match evaluate_baseline(strategy, &bars, &snapshot, now_ms, config) {
            Ok(result) => {
                println!(
                    "{} v{}: {:?}",
                    result.strategy_id, result.strategy_version, result.signal
                );
                for reason in &result.reasons {
                    println!("  - {reason}");
                }
                if let Some(candidate) = result.candidate {
                    println!("  candidate_id: {}", candidate.candidate_id.as_str());
                    println!("  snapshot_id: {}", candidate.snapshot_id);
                    println!("  entry: {}", candidate.entry);
                    println!("  stop: {}", candidate.stop);
                    println!("  target: {}", candidate.target);
                    println!("  expires_at_ms: {}", candidate.expires_at_ms);
                }
            }
            Err(StrategyError::Indicator(trading_analytics::IndicatorError::InsufficientData)) => {
                println!("{}: insufficient completed history", strategy.id());
            }
            Err(error) => {
                return Err(Error::new(
                    ErrorKind::InvalidData,
                    format!("{} evaluation failed: {error:?}", strategy.id()),
                )
                .into());
            }
        }
        println!();
    }

    println!("Research output only. Candidates are not orders or execution approvals.");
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
    println!("  desk market analyze BTC/USD 60");
    println!("  desk market ohlc XBTUSD 60");
    println!("  desk market depth XBTUSD 10");
    println!("All market commands use the unauthenticated public Kraken Spot API.");
    println!("No authenticated route or live trading command exists in this build.");
    println!(
        "Analyze uses public ticker + completed OHLC candles and emits research-only candidates."
    );
}
