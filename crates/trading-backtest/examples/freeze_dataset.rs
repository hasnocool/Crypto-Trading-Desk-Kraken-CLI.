//! ...
#![allow(clippy::expect_used)]

//!
//! Uses only the project's public market-data adapter (no credentials) and
//! writes canonical CSV files that `trading_backtest::parse_ohlcv_csv` and
//! `FrozenDataset` can ingest verbatim. The final not-yet-finalized candle is
//! excluded so every fixture contains only completed intervals.
//!
//! Usage: `cargo run -p trading-backtest --example freeze_dataset -- <out-dir>`

use std::io::Write as _;

use kraken_public::{KrakenPublicClient, OhlcInterval};
use trading_backtest::{DatasetError, FrozenDataset, parse_ohlcv_csv};
use trading_domain::{InstrumentId, Venue};

const CSV_HEADER: &str = "timestamp_ms,open,high,low,close,volume\n";

fn canonical_instrument(symbol: &str, base: &str, quote: &str) -> InstrumentId {
    InstrumentId::new(Venue::Kraken, symbol, base, quote).expect("valid instrument")
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let out_dir = args.next().ok_or("usage: freeze_dataset <out-dir>")?;
    std::fs::create_dir_all(&out_dir)?;

    // (symbol, base, quote, REST pair, intervals)
    let requests: Vec<(&str, &str, &str, &str, Vec<OhlcInterval>)> = vec![
        (
            "BTC/USD",
            "BTC",
            "USD",
            "XBTUSD",
            vec![OhlcInterval::OneHour, OhlcInterval::FourHours],
        ),
        (
            "ETH/USD",
            "ETH",
            "USD",
            "ETHUSD",
            vec![OhlcInterval::OneHour],
        ),
    ];

    let client = KrakenPublicClient::new()?;
    let mut written = 0_usize;
    for (symbol, base, quote, pair, intervals) in requests {
        for interval in intervals {
            let snapshot = client.ohlc(pair, interval).await?;
            let interval_ms = i64::from(interval.minutes()) * 60 * 1_000;
            // Keep only completed candles: the final row of a Kraken OHLC
            // response is the in-progress interval.
            let mut csv = String::from(CSV_HEADER);
            for candle in snapshot
                .candles
                .iter()
                .filter(|candle| !candle.is_current_interval)
            {
                let bar = trading_analytics::OhlcvBar::new(
                    candle.open_time_seconds.saturating_mul(1_000),
                    candle.open,
                    candle.high,
                    candle.low,
                    candle.close,
                    candle.volume,
                )
                .map_err(|_| DatasetError::InvalidBars)?;
                csv.push_str(&format!(
                    "{},{},{},{},{},{}\n",
                    bar.timestamp_ms, bar.open, bar.high, bar.low, bar.close, bar.volume,
                ));
            }

            let dataset_id = format!(
                "kraken-public-{}-{}m",
                symbol.replace('/', "").to_lowercase(),
                interval.minutes()
            );
            let instrument = canonical_instrument(symbol, base, quote);
            let bars = parse_ohlcv_csv(&csv)?;
            let frozen = FrozenDataset::freeze(dataset_id.clone(), instrument, interval_ms, bars)?;
            assert!(frozen.verify_integrity().is_ok(), "frozen hash check");

            let path = std::path::Path::new(&out_dir).join(format!("{dataset_id}.csv"));
            let mut file = std::fs::File::create(&path)?;
            file.write_all(csv.as_bytes())?;
            println!(
                "wrote {} ({} completed candles, sha256 {})",
                path.display(),
                frozen.manifest().bar_count(),
                frozen.manifest().sha256()
            );
            written += 1;
            // The public REST limiter enforces at least ~1.1s between calls.
        }
    }
    println!("froze {written} datasets");
    Ok(())
}
