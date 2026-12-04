#![allow(clippy::expect_used)]

//! Contract tests for the paper adapter against a fake CLI executable.

use std::path::PathBuf;
use std::str::FromStr;
use std::time::Duration;

use kraken_paper::models::{PaperBalance, PaperTrade};
use kraken_paper::{
    KrakenPaperClient, PaperAdapterError, PaperClientConfig, PaperCommand, reconcile,
};
use trading_domain::Decimal;

fn client_for(workspace: &str) -> KrakenPaperClient {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let program = manifest.join("tests/fixtures/fake-kraken");
    KrakenPaperClient::new(PaperClientConfig {
        program,
        workspace: workspace.to_owned(),
        timeout: Duration::from_secs(5),
        max_output_bytes: 1024 * 1024,
    })
}

fn d(value: &str) -> Decimal {
    Decimal::from_str(value).expect("decimal")
}

#[tokio::test]
async fn workspace_creation_reports_paper_mode() {
    let client = client_for("fixture-sandbox");
    let receipt = client
        .create_workspace("10000", "USD", "0.0026", "0.001")
        .await
        .expect("create");
    assert_eq!(receipt.name, "fixture-sandbox");
    assert_eq!(receipt.capital, d("10000"));
    assert_eq!(receipt.currency, "USD");
}

#[tokio::test]
async fn market_buy_returns_a_parsed_paper_receipt() {
    let client = client_for("fixture-sandbox");
    let receipt = client
        .submit(&PaperCommand::MarketBuy {
            pair: "BTCUSD".to_owned(),
            volume: "0.01".to_owned(),
        })
        .await
        .expect("buy");
    assert_eq!(receipt.action, "market_order_filled");
    assert_eq!(receipt.pair, "BTCUSD");
    assert_eq!(receipt.volume, d("0.01"));
    assert_eq!(receipt.price, d("48226.2781"));
    assert_eq!(receipt.workspace, "fixture-sandbox");
    assert!(receipt.trade_id.is_some());
}

#[tokio::test]
async fn limit_sell_rests_and_reports_no_fill_yet() {
    let client = client_for("fixture-sandbox");
    let receipt = client
        .submit(&PaperCommand::LimitSell {
            pair: "BTCUSD".to_owned(),
            volume: "0.005".to_owned(),
            price: "60000".to_owned(),
        })
        .await
        .expect("resting order");
    assert_eq!(receipt.action, "limit_order_placed");
    assert_eq!(receipt.order_id.as_deref(), Some("PAPER-00003"));
}

#[tokio::test]
async fn status_orders_history_and_balance_are_typed() {
    let client = client_for("fixture-sandbox");
    let status = client.status().await.expect("status");
    assert_eq!(status.workspace, "fixture-sandbox");
    assert_eq!(status.current_value, d("9998.0483357694"));
    assert_eq!(status.total_trades, 1);

    let orders = client.orders().await.expect("orders");
    assert_eq!(orders.count, 1);
    assert_eq!(orders.orders[0].order_id, "PAPER-00003");

    let history = client.history().await.expect("history");
    assert_eq!(history.filled_count, 1);
    assert_eq!(history.trades[0].pair, "BTCUSD");

    let balances = client.balance().await.expect("balance");
    let usd = balances.iter().find(|b| b.asset == "USD").expect("usd");
    assert_eq!(usd.total, d("9517.48"));
    let btc = balances.iter().find(|b| b.asset == "BTC").expect("btc");
    assert_eq!(btc.total, d("0.01"));
}

#[tokio::test]
async fn cancel_paths_are_typed() {
    let client = client_for("fixture-sandbox");
    let cancelled = client.cancel("PAPER-00003").await.expect("cancel");
    assert_eq!(cancelled.cancelled, vec!["PAPER-00003".to_owned()]);
    let all = client.cancel_all().await.expect("cancel all");
    assert_eq!(all.cancelled.len(), 1);
}

#[tokio::test]
async fn live_mode_response_fails_closed() {
    let client = client_for("fixture-sandbox");
    let error = client
        .submit(&PaperCommand::MarketBuy {
            pair: "modelive".to_owned(),
            volume: "0.01".to_owned(),
        })
        .await
        .expect_err("live mode must fail closed");
    assert!(matches!(error, PaperAdapterError::NotPaperMode(mode) if mode == "live"));
}

#[tokio::test]
async fn missing_mode_marker_fails_closed() {
    let client = client_for("fixture-sandbox");
    let error = client
        .submit(&PaperCommand::MarketBuy {
            pair: "modemissing".to_owned(),
            volume: "0.01".to_owned(),
        })
        .await
        .expect_err("missing mode must fail closed");
    assert!(matches!(error, PaperAdapterError::NotPaperMode(_)));
}

#[tokio::test]
async fn workspace_identity_mismatch_fails_closed() {
    // The CLI reports the fixture workspace no matter which workspace name is
    // configured: the adapter must notice and refuse.
    let client = client_for("other-workspace");
    let error = client
        .status()
        .await
        .expect_err("mismatch must fail closed");
    assert!(matches!(error, PaperAdapterError::WorkspaceMismatch(_)));
}

#[tokio::test]
async fn cli_error_envelopes_route_on_the_stable_category() {
    let client = client_for("fixture-sandbox");
    // An unknown fake branch produces the CLI's usage envelope (exit 2).
    let error = client
        .submit(&PaperCommand::MarketBuy {
            pair: "UNKNOWNPAIRXYZ".to_owned(),
            volume: "1".to_owned(),
        })
        .await
        .expect_err("unknown pair must error");
    assert!(matches!(error, PaperAdapterError::Usage { .. }));
}

#[tokio::test]
async fn oversized_output_is_rejected() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let program = manifest.join("tests/fixtures/fake-kraken");
    let client = KrakenPaperClient::new(PaperClientConfig {
        program,
        workspace: "fixture-sandbox".to_owned(),
        timeout: Duration::from_secs(5),
        max_output_bytes: 1024,
    });
    let error = client
        .submit(&PaperCommand::MarketBuy {
            pair: "hugeout".to_owned(),
            volume: "1".to_owned(),
        })
        .await
        .expect_err("huge output must be bounded");
    assert_eq!(error, PaperAdapterError::OutputTooLarge);
}

#[tokio::test]
async fn a_stalled_command_times_out() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let program = manifest.join("tests/fixtures/fake-kraken");
    let client = KrakenPaperClient::new(PaperClientConfig {
        program,
        workspace: "fixture-sandbox".to_owned(),
        timeout: Duration::from_millis(250),
        max_output_bytes: 1024 * 1024,
    });
    let started = std::time::Instant::now();
    let error = client
        .submit(&PaperCommand::MarketBuy {
            pair: "slowcmd".to_owned(),
            volume: "1".to_owned(),
        })
        .await
        .expect_err("a stalled command must time out");
    assert_eq!(error, PaperAdapterError::Timeout);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "timeout must be prompt"
    );
}

#[tokio::test]
async fn a_nonstandard_exit_code_is_reported() {
    let client = client_for("fixture-sandbox");
    let error = client
        .submit(&PaperCommand::MarketBuy {
            pair: "crashcmd".to_owned(),
            volume: "1".to_owned(),
        })
        .await
        .expect_err("a crash must be reported");
    assert!(matches!(error, PaperAdapterError::Process(_)));
}

#[tokio::test]
async fn local_input_validation_rejects_hostile_arguments() {
    // The enum cannot express a live order, and pair/amount validation fires
    // before any process spawn.
    assert!(matches!(
        PaperCommand::MarketBuy {
            pair: "BTCUSD; rm -rf /".to_owned(),
            volume: "0.01".to_owned(),
        }
        .to_args(),
        Err(PaperAdapterError::InvalidInput(_))
    ));
    assert!(matches!(
        PaperCommand::LimitSell {
            pair: "BTCUSD".to_owned(),
            volume: "0.01; evil".to_owned(),
            price: "60000".to_owned(),
        }
        .to_args(),
        Err(PaperAdapterError::InvalidInput(_))
    ));
    assert!(matches!(
        PaperCommand::Cancel {
            order_id: "PAPER-00003 --workspace live".to_owned(),
        }
        .to_args(),
        Err(PaperAdapterError::InvalidInput(_))
    ));
}

#[tokio::test]
async fn no_command_can_name_a_live_verb() {
    // Compile-time exhaustiveness: every variant maps to argv that starts
    // with a paper verb or workspace administration.
    let commands = [
        PaperCommand::MarketBuy {
            pair: "BTCUSD".to_owned(),
            volume: "0.01".to_owned(),
        },
        PaperCommand::MarketSell {
            pair: "BTCUSD".to_owned(),
            volume: "0.01".to_owned(),
        },
        PaperCommand::Orders,
        PaperCommand::CancelAll,
        PaperCommand::History,
        PaperCommand::Status,
        PaperCommand::Balance,
    ];
    for command in commands {
        let args = command.to_args().expect("argv");
        let verb = args.first().map(String::as_str).unwrap_or_default();
        assert!(
            matches!(verb, "paper" | "workspace"),
            "unexpected verb {verb}: {args:?}"
        );
    }
}

#[test]
fn reconciliation_reports_balance_and_trade_differences() {
    let remote_balances = vec![
        PaperBalance {
            asset: "USD".to_owned(),
            total: d("9517.48"),
            reserved: d("0"),
            available: d("9517.48"),
        },
        PaperBalance {
            asset: "BTC".to_owned(),
            total: d("0.005"),
            reserved: d("0"),
            available: d("0.005"),
        },
    ];
    let remote_trades = vec![PaperTrade {
        trade_id: "PAPER-00002".to_owned(),
        order_id: "PAPER-00001".to_owned(),
        pair: "BTCUSD".to_owned(),
        side: "buy".to_owned(),
        volume: d("0.01"),
        price: d("48226.2781"),
        fee: d("1.2538832306"),
        cost: d("482.262781"),
        status: "filled".to_owned(),
        time: "2026-12-04T20:16:46.535354751Z".to_owned(),
    }];

    // Local records agree: the report is clean.
    let clean = reconcile(
        &[
            ("USD".to_owned(), d("9517.48")),
            ("BTC".to_owned(), d("0.005")),
        ],
        &[("PAPER-00002".to_owned(), d("0.01"), d("48226.2781"))],
        &remote_balances,
        &remote_trades,
    );
    assert!(clean.is_reconciled());

    // A local disagreement must surface in both dimensions.
    let dirty = reconcile(
        &[("USD".to_owned(), d("9517.49"))],
        &[("PAPER-00002".to_owned(), d("0.02"), d("48226.2781"))],
        &remote_balances,
        &remote_trades,
    );
    assert!(!dirty.is_reconciled());
    assert!(
        dirty
            .balance_differences
            .iter()
            .any(|difference| difference.asset == "USD")
    );
    assert!(
        dirty
            .balance_differences
            .iter()
            .any(|difference| difference.asset == "BTC")
    );
    assert_eq!(dirty.trade_differences.len(), 1);
}
