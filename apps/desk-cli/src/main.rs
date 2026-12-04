#![forbid(unsafe_code)]

//! Local operator CLI. Market commands use Kraken's unauthenticated public API.
//! No authenticated/account endpoint or live execution command is exposed.

use std::io::{Error, ErrorKind};
use std::process::ExitCode;
use std::str::FromStr;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use kraken_paper::{KrakenPaperClient, PaperClientConfig, PaperCommand};
use kraken_public::{KrakenPublicClient, OhlcInterval, fetch_instrument_catalogue};
use tokio::io::AsyncReadExt;
use trading_analytics::OhlcvBar;
use trading_backtest::{
    BacktestConfig, ExecutionModel, FrozenDataset, MAX_CSV_BYTES, parse_ohlcv_csv,
    render_report_text, run_backtest,
};
use trading_domain::{Decimal, ExecutionMode, InstrumentId, Venue};
use trading_paper::{PaperJournalStore, PaperLedger};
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
            println!("local paper portfolio: available");
            println!("live trading: unavailable in this build");
        }
        Some("market") => market_command(&args[1..]).await?,
        Some("backtest") => backtest_command(&args[1..]).await?,
        Some("paper") => paper_command(&args[1..]).await?,
        Some("serve") => serve_command(&args[1..]).await?,
        Some("kraken") => kraken_paper_command(&args[1..]).await?,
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

async fn backtest_command(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    if args.len() < 9 || args.len() > 12 {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "usage: desk backtest <csv> <BASE/QUOTE> <interval-ms> <trend|mean-reversion|breakout|no-trade> <tick-size> <fee-bps> <half-spread-bps> <slippage-bps> <participation-bps> [position-notional] [starting-cash] [report-path]",
        ).into());
    }

    let path = &args[0];
    let (base, quote) = args[1]
        .split_once('/')
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "symbol must use BASE/QUOTE"))?;
    let base = base.trim().to_ascii_uppercase();
    let quote = quote.trim().to_ascii_uppercase();
    if base.is_empty() || quote.is_empty() || base.contains('/') || quote.contains('/') {
        return Err(Error::new(ErrorKind::InvalidInput, "invalid BASE/QUOTE symbol").into());
    }
    let symbol = format!("{base}/{quote}");
    let interval_ms = args[2].parse::<i64>()?;
    if interval_ms <= 0 {
        return Err(Error::new(ErrorKind::InvalidInput, "interval-ms must be positive").into());
    }
    let strategy = match args[3].as_str() {
        "trend" | "trend-following" => BaselineStrategy::TrendFollowing,
        "mean-reversion" => BaselineStrategy::MeanReversion,
        "breakout" => BaselineStrategy::Breakout,
        "no-trade" => BaselineStrategy::NoTrade,
        _ => return Err(Error::new(ErrorKind::InvalidInput, "unknown baseline strategy").into()),
    };

    // Bound the asynchronous file read before allocating an unbounded buffer.
    let file = tokio::fs::File::open(path).await?;
    let mut bounded = file.take(u64::try_from(MAX_CSV_BYTES).unwrap_or(33_554_432) + 1);
    let mut bytes = Vec::with_capacity(1024 * 1024);
    bounded.read_to_end(&mut bytes).await?;
    if bytes.len() > MAX_CSV_BYTES {
        return Err(Error::new(ErrorKind::InvalidData, "CSV exceeds the 32 MiB limit").into());
    }
    let instrument = InstrumentId::new(Venue::Kraken, symbol, base, quote)
        .map_err(|_| Error::new(ErrorKind::InvalidInput, "invalid Kraken Spot instrument"))?;

    let parse_decimal = |index: usize, fallback: &str, label: &str| -> Result<Decimal, Error> {
        let raw = args.get(index).map(String::as_str).unwrap_or(fallback);
        Decimal::from_str(raw)
            .map_err(|_| Error::new(ErrorKind::InvalidInput, format!("invalid {label} decimal")))
    };
    let strategy_config = StrategyConfig {
        bar_interval_ms: interval_ms,
        ..StrategyConfig::default()
    };
    let config = BacktestConfig {
        strategy,
        strategy_config,
        starting_cash: parse_decimal(10, "10000", "starting cash")?,
        position_notional: parse_decimal(9, "100", "position notional")?,
        minimum_notional: Decimal::from_str("5").map_err(|_| {
            Error::new(ErrorKind::InvalidInput, "invalid built-in minimum notional")
        })?,
        execution: ExecutionModel {
            tick_size: parse_decimal(4, "0", "tick size")?,
            fee_bps: args[5].parse::<u16>()?,
            half_spread_bps: args[6].parse::<u16>()?,
            slippage_bps: args[7].parse::<u16>()?,
            max_participation_bps: args[8].parse::<u16>()?,
        },
    };

    // CSV parsing, canonical hashing and replay are CPU work; move all of
    // them off Tokio's async worker after the bounded asynchronous file read.
    let report = tokio::task::spawn_blocking(move || {
        let csv = std::str::from_utf8(&bytes).map_err(|error| error.to_string())?;
        let bars = parse_ohlcv_csv(csv).map_err(|error| format!("invalid OHLCV CSV: {error:?}"))?;
        let dataset = FrozenDataset::freeze("local-csv-import-v1", instrument, interval_ms, bars)
            .map_err(|error| format!("dataset validation failed: {error:?}"))?;
        run_backtest(&dataset, config).map_err(|error| format!("backtest failed: {error:?}"))
    })
    .await?
    .map_err(|message| Error::new(ErrorKind::InvalidData, message))?;
    if let Some(output_path) = args.get(11) {
        tokio::fs::write(output_path, render_report_text(&report)).await?;
        println!("report export: {output_path}");
    }
    println!("Historical backtest — research only");
    println!("dataset: {}", report.dataset.dataset_id());
    println!("sha256: {}", report.dataset.sha256());
    println!("instrument: {}", report.dataset.instrument().symbol());
    println!("bars: {}", report.dataset.bar_count());
    println!(
        "window: {} .. {}",
        report.evaluation_start_ms, report.evaluation_end_ms
    );
    println!(
        "strategy: {} v{}",
        report.strategy_id, report.strategy_version
    );
    println!(
        "execution assumptions: fee={} bps/side, half-spread={} bps/side, slippage={} bps/side, participation={} bps, tick={}",
        report.execution.fee_bps,
        report.execution.half_spread_bps,
        report.execution.slippage_bps,
        report.execution.max_participation_bps,
        report.execution.tick_size,
    );
    println!("completed trades: {}", report.metrics.completed_trades);
    println!("unfilled orders: {}", report.metrics.unfilled_orders);
    println!("partial entries: {}", report.metrics.partial_entry_fills);
    println!("fees paid: {}", report.metrics.fees_paid);
    println!("realized net P&L: {}", report.metrics.realized_net_pnl);
    println!(
        "buy-and-hold benchmark P&L: {}",
        report.metrics.buy_and_hold_net_pnl
    );
    println!("marked total P&L: {}", report.metrics.total_net_pnl);
    println!("return: {} bps", report.metrics.total_return_bps);
    println!("maximum drawdown: {} bps", report.metrics.max_drawdown_bps);
    println!("final cash: {}", report.metrics.final_cash);
    println!("final marked equity: {}", report.metrics.final_equity);
    if let Some(position) = report.open_position {
        println!(
            "open position: {} remaining at {}; pending exit: {:?}",
            position.remaining_quantity, position.average_entry_price, position.pending_exit,
        );
    }
    println!("experiment id: {}", report.experiment_id);
    println!("No live Kraken routes or order execution are used.");
    println!("OHLC bar fills are approximations; they are not exchange trade or queue evidence.");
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

/// Live Kraken spot paper trading: simulated money at live public prices.
///
/// The adapter only drives the Kraken CLI's paper commands; no live order,
/// funding, withdrawal, or futures path exists in `PaperCommand`, and every
/// response must carry `"mode":"paper"` or the operation fails closed.
async fn kraken_paper_command(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let rest = match args.first().map(String::as_str) {
        Some("paper") => &args[1..],
        _ => args,
    };
    let action = rest.first().map(String::as_str).ok_or_else(|| {
        Error::new(
            ErrorKind::InvalidInput,
            "usage: desk kraken paper <init|status|balance|orders|history|buy|sell|cancel> <workspace> ...",
        )
    })?;
    let workspace = rest
        .get(1)
        .cloned()
        .unwrap_or_else(|| "desk-sandbox".to_owned());
    let client = KrakenPaperClient::new(PaperClientConfig::new(workspace));

    match action {
        "init" => {
            let receipt = client
                .create_workspace("10000", "USD", "0.0026", "0.001")
                .await?;
            println!(
                "created paper workspace {} ({} {}, fee {} , slippage {})",
                receipt.name,
                receipt.capital,
                receipt.currency,
                receipt.fee_rate,
                receipt.slippage_rate
            );
        }
        "status" => {
            let status = client.status().await?;
            println!(
                "paper workspace {}: value {} {} (unrealized {}), trades {}, open orders {}",
                status.workspace,
                status.current_value,
                status.starting_currency,
                status.unrealized_pnl,
                status.total_trades,
                status.open_orders
            );
        }
        "balance" => {
            for balance in client.balance().await? {
                println!(
                    "{}: total {} (reserved {}, available {})",
                    balance.asset, balance.total, balance.reserved, balance.available
                );
            }
        }
        "orders" => {
            let orders = client.orders().await?;
            for order in &orders.orders {
                println!(
                    "{} {} {} {} @ {} (reserved {} {})",
                    order.order_id,
                    order.side,
                    order.order_type,
                    order.volume,
                    order.price,
                    order.reserved_amount,
                    order.reserved_asset
                );
            }
            println!("{} open paper orders", orders.count);
        }
        "history" => {
            let history = client.history().await?;
            for trade in &history.trades {
                println!(
                    "{} {} {} {} @ {} fee {} ({} at {})",
                    trade.trade_id,
                    trade.side,
                    trade.volume,
                    trade.pair,
                    trade.price,
                    trade.fee,
                    trade.status,
                    trade.time
                );
            }
            println!(
                "{} filled, {} cancelled paper trades",
                history.filled_count, history.cancelled_count
            );
        }
        "buy" | "sell" => {
            let pair = rest.get(2).ok_or_else(|| {
                Error::new(
                    ErrorKind::InvalidInput,
                    "usage: desk paper kraken buy <pair> <volume> [price]",
                )
            })?;
            let volume = rest.get(3).ok_or_else(|| {
                Error::new(
                    ErrorKind::InvalidInput,
                    "usage: desk paper kraken buy <pair> <volume> [price]",
                )
            })?;
            let command = match (action, rest.get(4)) {
                ("buy", None) => PaperCommand::MarketBuy {
                    pair: pair.clone(),
                    volume: volume.clone(),
                },
                ("buy", Some(price)) => PaperCommand::LimitBuy {
                    pair: pair.clone(),
                    volume: volume.clone(),
                    price: price.clone(),
                },
                ("sell", None) => PaperCommand::MarketSell {
                    pair: pair.clone(),
                    volume: volume.clone(),
                },
                ("sell", Some(price)) => PaperCommand::LimitSell {
                    pair: pair.clone(),
                    volume: volume.clone(),
                    price: price.clone(),
                },
                _ => unreachable!("matched action"),
            };
            let receipt = client.submit(&command).await?;
            println!(
                "{} {} {} {} @ {} in {}{}",
                receipt.action,
                receipt.side,
                receipt.volume,
                receipt.pair,
                receipt.price,
                receipt.workspace,
                receipt
                    .trade_id
                    .as_ref()
                    .map(|id| format!(" (trade {id})"))
                    .unwrap_or_default()
            );
        }
        "cancel" => {
            let order_id = rest.get(2).ok_or_else(|| {
                Error::new(
                    ErrorKind::InvalidInput,
                    "usage: desk paper kraken cancel <order-id>",
                )
            })?;
            let cancelled = client.cancel(order_id).await?;
            println!("cancelled {} paper orders", cancelled.cancelled.len());
        }
        "reconcile" => {
            // Compare the local paper journal with the Kraken paper workspace.
            let journal = rest.get(2).ok_or_else(|| {
                Error::new(
                    ErrorKind::InvalidInput,
                    "usage: desk kraken paper reconcile <workspace> <journal-path>",
                )
            })?;
            let store = PaperJournalStore::new(journal);
            let session =
                trading_paper::PaperSession::open(trading_paper::PaperConfig::default(), store)
                    .await
                    .map_err(|error| {
                        Error::new(ErrorKind::NotFound, format!("journal: {error}"))
                    })?;
            let ledger = session.ledger();

            // Local balances: quote cash plus any open positions.
            let mut local_balances: Vec<(String, Decimal)> =
                vec![("USD".to_owned(), ledger.cash())];
            for position in ledger.positions() {
                local_balances.push((position.instrument.base().to_owned(), position.quantity));
            }
            let remote_balances = client.balance().await?;
            let remote_history = client.history().await?;
            let balance_differences =
                kraken_paper::reconcile_balances(&local_balances, &remote_balances);
            println!("paper workspace {}:", client.config().workspace);
            println!("  local fills recorded: {}", ledger.fills().len());
            println!("  workspace filled trades: {}", remote_history.filled_count);
            if balance_differences.is_empty()
                && ledger.fills().len() as u64 == remote_history.filled_count
            {
                println!("  reconciled: balances and trade counts agree");
            } else {
                for difference in &balance_differences {
                    println!(
                        "  MISMATCH {}: local {} vs workspace {}",
                        difference.asset, difference.local, difference.remote
                    );
                }
                if ledger.fills().len() as u64 != remote_history.filled_count {
                    println!(
                        "  MISMATCH trade count: local {} vs workspace {}",
                        ledger.fills().len(),
                        remote_history.filled_count
                    );
                }
            }
        }
        other => {
            return Err(Error::new(
                ErrorKind::InvalidInput,
                format!("unknown paper action: {other}"),
            )
            .into());
        }
    }
    Ok(())
}

/// Serve the local read-only API over an existing paper journal.
async fn serve_command(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let path = args.first().ok_or_else(|| {
        Error::new(
            ErrorKind::InvalidInput,
            "usage: desk serve <journal-path> [bind-address] [port]",
        )
    })?;
    let mut config = desk_api::ApiConfig::default();
    if let Some(address) = args.get(1) {
        config.bind_address = address.clone();
    }
    if let Some(port) = args.get(2) {
        config.port = port
            .parse()
            .map_err(|_| Error::new(ErrorKind::InvalidInput, "port must be a number"))?;
    }
    let store = PaperJournalStore::new(path);
    let session = trading_paper::PaperSession::open(trading_paper::PaperConfig::default(), store)
        .await
        .map_err(|error| Error::new(ErrorKind::NotFound, format!("journal: {error}")))?;
    println!(
        "serving read-only desk API on {} (Ctrl-C to stop)",
        config.socket_address()?
    );
    desk_api::serve(
        config,
        Arc::new(desk_api::PaperSessionState::new(Arc::new(
            tokio::sync::Mutex::new(session),
        ))),
    )
    .await
}

async fn paper_command(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let action = args.first().map(String::as_str).ok_or_else(|| Error::new(
        ErrorKind::InvalidInput,
        "usage: desk paper <init|status|pause|resume|kill> <journal-path> [starting-cash|reason]",
    ))?;
    let path = args.get(1).ok_or_else(|| {
        Error::new(
            ErrorKind::InvalidInput,
            "paper command requires a journal path",
        )
    })?;
    let store = PaperJournalStore::new(path);

    match action {
        "init" => {
            if args.len() != 3 {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    "usage: desk paper init <journal-path> <starting-cash>",
                ).into());
            }
            if store.load().await?.is_some() {
                return Err(Error::new(
                    ErrorKind::AlreadyExists, "paper journal already contains a portfolio",
                ).into());
            }
            let cash = Decimal::from_str(&args[2])
                .map_err(|_| Error::new(ErrorKind::InvalidInput, "invalid starting-cash decimal"))?;
            let now_ms = current_time_ms()?;
            let ledger = PaperLedger::new(cash, now_ms)?;
            store.save(&ledger).await?;
            println!("Created local paper portfolio (simulated funds only)");
            println!("starting_cash: {}", ledger.starting_cash());
            println!("journal: {}", store.path().display());
        }
        "status" => {
            if args.len() != 2 {
                return Err(Error::new(
                    ErrorKind::InvalidInput, "usage: desk paper status <journal-path>"
                ).into());
            }
            let ledger = store.load().await?.ok_or_else(|| Error::new(
                ErrorKind::NotFound, "paper journal not found; initialize it first"
            ))?;
            let equity = ledger.equity()?;
            println!("LOCAL PAPER PORTFOLIO — SIMULATED ONLY");
            println!("starting_cash: {}", ledger.starting_cash());
            println!("cash: {}", ledger.cash());
            println!("equity: {}", equity);
            println!("realized_net_pnl: {}", ledger.realized_net_pnl());
            println!("fees_paid: {}", ledger.fees_paid());
            println!("daily_drawdown_bps: {}", ledger.daily_drawdown_bps()?);
            println!("positions: {}", ledger.positions().len());
            println!("open_orders: {}", ledger.orders().iter().filter(|order| order.status.is_open()).count());
            println!("journal_events: {}", ledger.events().len());
            println!("paused: {}", ledger.is_paused());
            println!("killed: {}", ledger.is_killed());
            for position in ledger.positions() {
                println!(
                    "position {} {} qty={} avg_entry={} mark={} stop={} target={}",
                    position.instrument.symbol(),
                    position.candidate_id,
                    position.quantity,
                    position.average_entry_price,
                    position.mark_price,
                    position.stop_price,
                    position.target_price,
                );
            }
            println!("journal: {}", store.path().display());
        }
        "pause" | "kill" => {
            if args.len() < 3 {
                return Err(Error::new(
                    ErrorKind::InvalidInput,
                    format!("usage: desk paper {action} <journal-path> <reason>"),
                ).into());
            }
            let reason = args[2..].join(" ");
            let now_ms = current_time_ms()?;
            let mut ledger = store.load().await?.ok_or_else(|| Error::new(
                ErrorKind::NotFound, "paper journal not found; initialize it first"
            ))?;
            if action == "pause" {
                ledger.pause(&reason, now_ms)?;
            } else {
                ledger.kill(&reason, now_ms)?;
            }
            store.save(&ledger).await?;
            println!("paper portfolio {action} applied");
            println!("new entries blocked: true");
            println!("killed: {}", ledger.is_killed());
        }
        "resume" => {
            if args.len() != 2 {
                return Err(Error::new(
                    ErrorKind::InvalidInput, "usage: desk paper resume <journal-path>"
                ).into());
            }
            let now_ms = current_time_ms()?;
            let mut ledger = store.load().await?.ok_or_else(|| Error::new(
                ErrorKind::NotFound, "paper journal not found; initialize it first"
            ))?;
            ledger.resume(now_ms)?;
            store.save(&ledger).await?;
            println!("paper portfolio resumed (kill switch remains latched if previously killed)");
        }
        _ => return Err(Error::new(
            ErrorKind::InvalidInput,
            "usage: desk paper <init|status|pause|resume|kill> <journal-path> [starting-cash|reason]",
        ).into()),
    }
    Ok(())
}

fn current_time_ms() -> Result<i64, Error> {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::new(ErrorKind::InvalidData, "system clock is before Unix epoch"))?
            .as_millis(),
    )
    .map_err(|_| Error::new(ErrorKind::InvalidData, "system clock timestamp overflow"))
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
    println!(
        "  desk backtest <csv> <BASE/QUOTE> <interval-ms> <strategy> <tick> <fee-bps> <half-spread-bps> <slippage-bps> <participation-bps> [notional] [cash]"
    );
    println!("  desk paper init <journal-path> <starting-cash>");
    println!("  desk paper status <journal-path>");
    println!("  desk paper pause <journal-path> <reason>");
    println!("  desk paper resume <journal-path>");
    println!("  desk paper kill <journal-path> <reason>");
    println!("All market commands use the unauthenticated public Kraken Spot API.");
    println!(
        "Paper portfolio commands use simulated funds and an append-only event journal (rewritten atomically on save)."
    );
    println!("No authenticated route or live trading command exists in this build.");
    println!(
        "Analyze uses public ticker + completed OHLC candles and emits research-only candidates."
    );
}
