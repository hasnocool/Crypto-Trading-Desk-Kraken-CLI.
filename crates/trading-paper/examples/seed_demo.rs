//! Seed a local paper journal with a small deterministic demo history.
#![allow(clippy::expect_used)]
//!
//! Opens (or creates) the journal at the given path, submits one research
//! candidate, fills its entry on a marketable tick, and records one resting
//! protective exit. Used to exercise the local API and dashboard.
//!
//! Usage: `cargo run -p trading-paper --example seed_demo -- <journal-path>`

use std::str::FromStr;

use trading_domain::{
    CandidateId, CandidateSide, DataQuality, Decimal, InstrumentId, MarketSnapshot, StrategyId,
    TradeCandidate, Venue,
};
use trading_paper::{PaperConfig, PaperJournalStore, PaperSession};

fn d(value: &str) -> Decimal {
    Decimal::from_str(value).expect("fixture decimal")
}

fn candidate() -> TradeCandidate {
    TradeCandidate {
        candidate_id: CandidateId::new("demo-candidate-1").expect("candidate id"),
        instrument: InstrumentId::new(Venue::Kraken, "BTC/USD", "BTC", "USD").expect("instrument"),
        strategy_id: StrategyId::new("breakout").expect("strategy"),
        strategy_version: "1.0.0".to_owned(),
        snapshot_id: "demo-snapshot-1".to_owned(),
        created_at_ms: 1_000,
        expires_at_ms: 600_000,
        side: CandidateSide::Long,
        entry: d("100"),
        stop: d("95"),
        target: d("110"),
        thesis: "seeded demo candidate".to_owned(),
    }
}

fn snapshot(at_ms: i64, bid: &str, ask: &str) -> MarketSnapshot {
    MarketSnapshot {
        snapshot_id: "demo-snapshot-1".to_owned(),
        instrument: candidate().instrument,
        observed_at_ms: at_ms,
        received_at_ms: at_ms,
        bid: Some(d(bid)),
        ask: Some(d(ask)),
        last: Some(d("100")),
        base_volume_24h: Some(d("1000")),
        quality: DataQuality::Valid,
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("usage: seed_demo <journal-path>")?;
    let store = PaperJournalStore::new(&path);
    let starting_cash = d("10000");

    let mut session = match store.load().await? {
        Some(_) => PaperSession::open(PaperConfig::default(), store).await?,
        None => PaperSession::create(PaperConfig::default(), store, starting_cash, 1_000).await?,
    };

    let outcome = session
        .submit_candidate(&candidate(), &snapshot(2_000, "99.8", "100.0"), 2_000)
        .await?;
    println!(
        "submitted: order={} replay={}",
        outcome
            .order
            .as_ref()
            .map(|order| order.order_id.clone())
            .unwrap_or_else(|| "none".to_owned()),
        outcome.idempotent_replay
    );

    // A tick whose ask is below the candidate limit makes the entry marketable.
    let fill_tick = snapshot(2_100, "99.7", "99.9");
    let filled = session.process_market(&fill_tick, d("1"), 2_100).await?;
    println!("entry fills: {}", filled.fills.len());

    // A tick well below the stop triggers the protective exit and closes the
    // position, leaving a completed trade in the journal.
    let stop_tick = snapshot(2_200, "94.9", "95.1");
    let closed = session.process_market(&stop_tick, d("1"), 2_200).await?;
    println!("stop exit fills: {}", closed.fills.len());

    let ledger = session.ledger();
    println!(
        "ledger: cash={} equity={} realized={} positions={} orders={} fills={}",
        ledger.cash(),
        ledger.equity()?,
        ledger.realized_net_pnl(),
        ledger.positions().len(),
        ledger.orders().len(),
        ledger.fills().len(),
    );
    Ok(())
}
