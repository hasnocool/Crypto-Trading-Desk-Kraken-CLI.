//! Reconciliation between the local paper ledger and the Kraken paper
//! workspace. The local ledger is the operator's record; the workspace is the
//! exchange-side simulation. Both must agree before any result is trusted.

use trading_domain::Decimal;

use crate::models::{PaperBalance, PaperTrade};

/// One balance disagreement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BalanceDifference {
    pub asset: String,
    pub local: Decimal,
    pub remote: Decimal,
}

/// One trade-record disagreement.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TradeDifference {
    pub trade_id: String,
    pub detail: String,
}

/// The outcome of a reconciliation pass.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReconciliationReport {
    pub balance_differences: Vec<BalanceDifference>,
    pub trade_differences: Vec<TradeDifference>,
}

impl ReconciliationReport {
    pub fn is_reconciled(&self) -> bool {
        self.balance_differences.is_empty() && self.trade_differences.is_empty()
    }
}

/// Compare local and workspace balances by asset.
pub fn reconcile_balances(
    local: &[(String, Decimal)],
    remote: &[PaperBalance],
) -> Vec<BalanceDifference> {
    let mut differences = Vec::new();
    for (asset, local_amount) in local {
        match remote.iter().find(|balance| &balance.asset == asset) {
            Some(balance) if &balance.total == local_amount => {}
            Some(balance) => differences.push(BalanceDifference {
                asset: asset.clone(),
                local: *local_amount,
                remote: balance.total,
            }),
            None => differences.push(BalanceDifference {
                asset: asset.clone(),
                local: *local_amount,
                remote: Decimal::zero(),
            }),
        }
    }
    for balance in remote {
        if !local.iter().any(|(asset, _)| asset == &balance.asset) {
            differences.push(BalanceDifference {
                asset: balance.asset.clone(),
                local: Decimal::zero(),
                remote: balance.total,
            });
        }
    }
    differences
}

/// Compare local trade records with the workspace's filled history by trade id.
pub fn reconcile_trades(
    local: &[(String, Decimal, Decimal)],
    remote: &[PaperTrade],
) -> Vec<TradeDifference> {
    let mut differences = Vec::new();
    for (trade_id, local_volume, local_price) in local {
        match remote.iter().find(|trade| &trade.trade_id == trade_id) {
            Some(trade) => {
                if &trade.volume != local_volume || &trade.price != local_price {
                    differences.push(TradeDifference {
                        trade_id: trade_id.clone(),
                        detail: format!(
                            "local volume {local_volume} price {local_price}, workspace volume {} price {}",
                            trade.volume, trade.price
                        ),
                    });
                }
            }
            None => differences.push(TradeDifference {
                trade_id: trade_id.clone(),
                detail: "missing from the Kraken paper workspace".to_owned(),
            }),
        }
    }
    for trade in remote {
        if !local
            .iter()
            .any(|(trade_id, _, _)| trade_id == &trade.trade_id)
        {
            differences.push(TradeDifference {
                trade_id: trade.trade_id.clone(),
                detail: "missing from the local ledger".to_owned(),
            });
        }
    }
    differences
}

/// Build the full report from local records and workspace state.
pub fn reconcile(
    local_balances: &[(String, Decimal)],
    local_trades: &[(String, Decimal, Decimal)],
    remote_balances: &[PaperBalance],
    remote_trades: &[PaperTrade],
) -> ReconciliationReport {
    ReconciliationReport {
        balance_differences: reconcile_balances(local_balances, remote_balances),
        trade_differences: reconcile_trades(local_trades, remote_trades),
    }
}
