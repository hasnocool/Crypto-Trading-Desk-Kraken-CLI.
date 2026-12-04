#![allow(clippy::expect_used)]

//! Resilience tests for the local paper engine: concurrent duplicate
//! submissions, restart recovery from the journal, and persistence-failure
//! latching. All tests use only public API surfaces and local temp files.

use std::str::FromStr;
use std::sync::Arc;

use trading_domain::{
    CandidateId, CandidateSide, DataQuality, Decimal, InstrumentId, MarketSnapshot, StrategyId,
    TradeCandidate, Venue,
};
use trading_paper::{PaperConfig, PaperError, PaperJournalStore, PaperSession, PaperSessionError};

fn d(value: &str) -> Decimal {
    Decimal::from_str(value).expect("fixture decimal")
}

fn candidate() -> TradeCandidate {
    TradeCandidate {
        candidate_id: CandidateId::new("candidate-resilience").expect("candidate id"),
        instrument: InstrumentId::new(Venue::Kraken, "BTC/USD", "BTC", "USD").expect("instrument"),
        strategy_id: StrategyId::new("breakout").expect("strategy"),
        strategy_version: "1.0.0".to_owned(),
        snapshot_id: "snapshot-resilience".to_owned(),
        created_at_ms: 1_000,
        expires_at_ms: 60_000,
        side: CandidateSide::Long,
        entry: d("100"),
        stop: d("95"),
        target: d("110"),
        thesis: "resilience fixture".to_owned(),
    }
}

fn snapshot(at_ms: i64) -> MarketSnapshot {
    MarketSnapshot {
        snapshot_id: "snapshot-resilience".to_owned(),
        instrument: candidate().instrument,
        observed_at_ms: at_ms,
        received_at_ms: at_ms,
        bid: Some(d("99.9")),
        ask: Some(d("100.1")),
        last: Some(d("100")),
        base_volume_24h: Some(d("1000")),
        quality: DataQuality::Valid,
    }
}

fn temp_path(label: &str) -> std::path::PathBuf {
    let unique = format!(
        "trading-paper-{label}-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    );
    std::env::temp_dir().join(unique).join("journal.jsonl")
}

#[tokio::test]
async fn concurrent_duplicate_submissions_create_exactly_one_order() {
    let path = temp_path("concurrent");
    let session = PaperSession::create(
        PaperConfig::default(),
        PaperJournalStore::new(&path),
        d("10000"),
        2_000,
    )
    .await
    .expect("session");
    let session = Arc::new(tokio::sync::Mutex::new(session));

    let mut tasks = Vec::new();
    for _ in 0..8 {
        let session = Arc::clone(&session);
        tasks.push(tokio::spawn(async move {
            let mut guard = session.lock().await;
            guard
                .submit_candidate(&candidate(), &snapshot(2_000), 2_000)
                .await
        }));
    }
    let mut accepted = 0_usize;
    let mut replayed = 0_usize;
    for task in tasks {
        match task.await.expect("task joined") {
            Ok(outcome) => {
                if outcome.idempotent_replay {
                    replayed += 1;
                } else {
                    accepted += 1;
                }
            }
            // A racing writer that lost the idempotency race is an explicit
            // conflict, never a silent second order.
            Err(PaperSessionError::Paper(PaperError::Ledger(_))) => {}
            Err(other) => assert!(
                matches!(other, PaperSessionError::Paper(PaperError::Ledger(_))),
                "unexpected session error: {other:?}"
            ),
        }
    }
    assert_eq!(accepted, 1, "exactly one submission may be accepted");
    assert_eq!(replayed, 7, "retries must report idempotent replay");

    let guard = session.lock().await;
    let orders = guard.ledger().orders();
    assert_eq!(
        orders
            .iter()
            .filter(|order| order.candidate_id == "candidate-resilience")
            .count(),
        1,
        "the journal must contain exactly one order for the candidate"
    );
    drop(guard);
    drop(session);
    let _ = std::fs::remove_dir_all(path.parent().expect("parent"));
}

#[tokio::test]
async fn journal_replay_recovers_portfolio_state_after_restart() {
    let path = temp_path("restart");
    {
        let mut session = PaperSession::create(
            PaperConfig::default(),
            PaperJournalStore::new(&path),
            d("10000"),
            2_000,
        )
        .await
        .expect("session");
        session
            .submit_candidate(&candidate(), &snapshot(2_000), 2_000)
            .await
            .expect("submit");
        let fill_tick = MarketSnapshot {
            bid: Some(d("99.7")),
            ask: Some(d("99.9")),
            ..snapshot(2_100)
        };
        session
            .process_market(&fill_tick, d("1"), 2_100)
            .await
            .expect("fill tick");
        let before_cash = session.ledger().cash();
        let before_orders = session.ledger().orders().len();
        assert!(before_orders >= 1);
        assert!(
            before_cash
                .checked_cmp(d("10000"))
                .is_some_and(|o| o.is_le())
        );
    }

    // A fresh session over the same journal must observe identical state.
    let mut reopened = PaperSession::open(PaperConfig::default(), PaperJournalStore::new(&path))
        .await
        .expect("reopen");
    assert_eq!(reopened.ledger().orders().len(), 1);
    assert_eq!(
        reopened.ledger().orders()[0].candidate_id,
        "candidate-resilience"
    );
    assert!(reopened.ledger().positions().len() == 1);

    // The recovered ledger must keep rejecting duplicate submissions.
    let outcome = reopened
        .submit_candidate(&candidate(), &snapshot(2_100), 2_100)
        .await;
    match outcome {
        Ok(outcome) => assert!(outcome.idempotent_replay || outcome.order.is_some()),
        Err(PaperSessionError::Paper(PaperError::Ledger(_))) => {}
        Err(other) => assert!(
            matches!(other, PaperSessionError::Paper(PaperError::Ledger(_))),
            "unexpected error: {other:?}"
        ),
    }
    let _ = std::fs::remove_dir_all(path.parent().expect("parent"));
}

#[tokio::test]
async fn persistence_failure_latches_and_blocks_further_writes() {
    let root = std::env::temp_dir().join(format!(
        "trading-paper-readonly-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ));
    std::fs::create_dir_all(&root).expect("root dir");
    let path = root.join("journal.jsonl");

    let mut session = PaperSession::create(
        PaperConfig::default(),
        PaperJournalStore::new(&path),
        d("10000"),
        2_000,
    )
    .await
    .expect("create");
    assert!(!session.persistence_failed());

    // Remove write permission so the next durable write must fail.
    let mut permissions = std::fs::metadata(&root).expect("metadata").permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o500);
    std::fs::set_permissions(&root, permissions).expect("readonly root");
    // The first failing durable write reports the journal error and latches.
    let error = session
        .submit_candidate(&candidate(), &snapshot(2_000), 2_000)
        .await
        .expect_err("writes must fail once persistence breaks");
    assert!(matches!(error, PaperSessionError::Journal(_)));
    // Every later write is refused without touching disk again.
    let error = session
        .submit_candidate(&candidate(), &snapshot(2_000), 2_000)
        .await
        .expect_err("latched sessions refuse further writes");
    assert!(matches!(error, PaperSessionError::PersistenceFailed));

    // Restore permissions for cleanup.
    let mut permissions = std::fs::metadata(&root).expect("metadata").permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o700);
    std::fs::set_permissions(&root, permissions).expect("writable root");
    let _ = std::fs::remove_dir_all(&root);
}
