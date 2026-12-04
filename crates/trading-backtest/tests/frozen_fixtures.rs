#![allow(clippy::expect_used)]

//! Verify the committed frozen fixtures: they are independently sourced public
//! Kraken OHLCV data, re-hashed and replayed deterministically on every run.

use std::path::PathBuf;
use std::str::FromStr;

use trading_backtest::ExecutionModel;
use trading_backtest::{BacktestConfig, FrozenDataset, parse_ohlcv_csv, run_backtest};
use trading_domain::{Decimal, InstrumentId, Venue};
use trading_strategy::{BaselineStrategy, StrategyConfig};

fn d(value: &str) -> Decimal {
    Decimal::from_str(value).expect("fixture decimal")
}

/// (file, symbol, base, quote, interval_ms)
const FIXTURES: &[(&str, &str, &str, &str, i64)] = &[
    (
        "kraken-public-btcusd-60m.csv",
        "BTC/USD",
        "BTC",
        "USD",
        60 * 60 * 1_000,
    ),
    (
        "kraken-public-btcusd-240m.csv",
        "BTC/USD",
        "BTC",
        "USD",
        4 * 60 * 60 * 1_000,
    ),
    (
        "kraken-public-ethusd-60m.csv",
        "ETH/USD",
        "ETH",
        "USD",
        60 * 60 * 1_000,
    ),
];

fn fixture_path(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(file)
}

fn load(file: &str, symbol: &str, base: &str, quote: &str, interval_ms: i64) -> FrozenDataset {
    let csv = std::fs::read_to_string(fixture_path(file)).expect("fixture file");
    let bars = parse_ohlcv_csv(&csv).expect("fixture parses");
    let instrument =
        InstrumentId::new(Venue::Kraken, symbol, base, quote).expect("valid instrument");
    let dataset_id = file.trim_end_matches(".csv").to_owned();
    let frozen = FrozenDataset::freeze(dataset_id, instrument, interval_ms, bars)
        .expect("fixture freezes (regular timestamps, valid OHLC)");
    frozen.verify_integrity().expect("fixture integrity");
    frozen
}

fn config(interval_ms: i64) -> BacktestConfig {
    BacktestConfig {
        strategy: BaselineStrategy::Breakout,
        strategy_config: StrategyConfig {
            bar_interval_ms: interval_ms,
            ..StrategyConfig::default()
        },
        starting_cash: d("10000"),
        position_notional: d("100"),
        minimum_notional: d("5"),
        execution: ExecutionModel {
            fee_bps: 40,
            half_spread_bps: 5,
            slippage_bps: 5,
            tick_size: d("0.01"),
            max_participation_bps: 500,
        },
    }
}

#[test]
fn committed_fixtures_are_frozen_and_replayed_deterministically() {
    for (file, symbol, base, quote, interval_ms) in FIXTURES {
        let dataset = load(file, symbol, base, quote, *interval_ms);
        assert_eq!(
            dataset.manifest().bar_interval_ms(),
            *interval_ms,
            "{file}: interval"
        );
        assert!(
            dataset.manifest().bar_count() >= 500,
            "{file}: expected a deep fixture"
        );

        let first = run_backtest(&dataset, config(*interval_ms)).expect("first replay");
        assert_eq!(
            first.experiment_id,
            run_backtest(&dataset, config(*interval_ms))
                .expect("second replay")
                .experiment_id,
            "{file}: replay must be deterministic"
        );
        // The report carries the dataset manifest, so an experiment always
        // records the exact frozen data and hash it consumed.
        assert_eq!(first.dataset.sha256(), dataset.manifest().sha256());
        assert_eq!(first.dataset.bar_count(), dataset.manifest().bar_count());
        assert_eq!(first.strategy_id, BaselineStrategy::Breakout.id());
    }
}

#[test]
fn fixture_tampering_is_detected_by_the_manifest_hash() {
    let (file, symbol, base, quote, interval_ms) = FIXTURES[0];
    let csv = std::fs::read_to_string(fixture_path(file)).expect("fixture file");
    let mut lines: Vec<&str> = csv.lines().collect();
    // Perturb the final close to the candle's high: still a valid OHLC row,
    // but different content that must change the frozen hash.
    let last = lines.last_mut().expect("data row");
    let mut fields: Vec<&str> = last.split(',').collect();
    let high = fields[2].to_owned();
    fields[4] = &high;
    let tampered = lines.join("\n") + "\n";
    let bars = parse_ohlcv_csv(&tampered).expect("parses");
    let instrument =
        InstrumentId::new(Venue::Kraken, symbol, base, quote).expect("valid instrument");
    let frozen = FrozenDataset::freeze("tampered".to_owned(), instrument, interval_ms, bars)
        .expect("freezes");
    // Re-freezing recomputes the hash over tampered content, so integrity
    // passes, but the recorded manifest hash differs from the committed one.
    let committed = load(file, symbol, base, quote, interval_ms);
    assert_ne!(frozen.manifest().sha256(), committed.manifest().sha256());
}
