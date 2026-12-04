use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;
use trading_domain::Decimal;

use crate::error::KrakenPublicError;
use crate::models::{
    AssetPair, BookLevel, InstrumentPair, OhlcCandle, OhlcSnapshot, OrderBook, Ticker,
    TickerEventKind, TickerUpdate,
};

pub(crate) fn unix_time_millis() -> i64 {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
}

fn decimal_value(value: &Value) -> Result<Decimal, KrakenPublicError> {
    let raw = match value {
        Value::String(text) => text.clone(),
        Value::Number(number) => number.to_string(),
        _ => {
            return Err(KrakenPublicError::InvalidResponse(
                "expected a decimal string or number",
            ));
        }
    };
    Decimal::from_str(&raw).map_err(KrakenPublicError::from)
}

fn array_decimal(value: &Value, field: &str, index: usize) -> Result<Decimal, KrakenPublicError> {
    let values = value
        .get(field)
        .and_then(Value::as_array)
        .ok_or(KrakenPublicError::InvalidResponse("ticker field missing"))?;
    decimal_value(
        values
            .get(index)
            .ok_or(KrakenPublicError::InvalidResponse("ticker array too short"))?,
    )
}

fn optional_decimal(value: &Value, field: &str) -> Result<Option<Decimal>, KrakenPublicError> {
    match value.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(raw) => decimal_value(raw).map(Some),
    }
}

fn pair_result(result: &Value) -> Result<(&str, &Value), KrakenPublicError> {
    let object = result
        .as_object()
        .ok_or(KrakenPublicError::InvalidResponse(
            "result must be an object",
        ))?;
    object
        .iter()
        .find(|(key, _)| key.as_str() != "last")
        .map(|(key, value)| (key.as_str(), value))
        .ok_or(KrakenPublicError::InvalidResponse("pair data missing"))
}

pub(crate) fn parse_asset_pairs(result: &Value) -> Result<Vec<AssetPair>, KrakenPublicError> {
    let object = result
        .as_object()
        .ok_or(KrakenPublicError::InvalidResponse(
            "AssetPairs result must be an object",
        ))?;
    let mut pairs = Vec::with_capacity(object.len());

    for (pair_key, value) in object {
        let base_asset = value
            .get("base")
            .and_then(Value::as_str)
            .ok_or(KrakenPublicError::InvalidResponse("pair base is missing"))?;
        let quote_asset = value
            .get("quote")
            .and_then(Value::as_str)
            .ok_or(KrakenPublicError::InvalidResponse("pair quote is missing"))?;

        pairs.push(AssetPair {
            pair_key: pair_key.clone(),
            alt_name: value
                .get("altname")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned),
            websocket_name: value
                .get("wsname")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned),
            base_asset: base_asset.to_owned(),
            quote_asset: quote_asset.to_owned(),
            price_decimals: value
                .get("pair_decimals")
                .and_then(Value::as_u64)
                .and_then(|number| u32::try_from(number).ok()),
            lot_decimals: value
                .get("lot_decimals")
                .and_then(Value::as_u64)
                .and_then(|number| u32::try_from(number).ok()),
            minimum_order_volume: value.get("ordermin").map(decimal_value).transpose()?,
            minimum_order_cost: value.get("costmin").map(decimal_value).transpose()?,
            status: value
                .get("status")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned),
        });
    }

    Ok(pairs)
}

pub(crate) fn parse_instrument_catalogue(
    message: &Value,
) -> Result<Option<Vec<InstrumentPair>>, KrakenPublicError> {
    if message.get("success").and_then(Value::as_bool) == Some(false) {
        let error = message
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Kraken rejected the public instrument subscription");
        return Err(KrakenPublicError::Api(vec![error.to_owned()]));
    }
    if message.get("channel").and_then(Value::as_str) != Some("instrument")
        || message.get("type").and_then(Value::as_str) != Some("snapshot")
    {
        return Ok(None);
    }

    let data = message
        .get("data")
        .ok_or(KrakenPublicError::InvalidResponse(
            "instrument snapshot has no data object",
        ))?;
    let pairs =
        data.get("pairs")
            .and_then(Value::as_array)
            .ok_or(KrakenPublicError::InvalidResponse(
                "instrument snapshot has no pairs array",
            ))?;

    let parsed = pairs
        .iter()
        .map(|pair| {
            let symbol = pair.get("symbol").and_then(Value::as_str).ok_or(
                KrakenPublicError::InvalidResponse("instrument symbol missing"),
            )?;
            let base_asset = pair.get("base").and_then(Value::as_str).ok_or(
                KrakenPublicError::InvalidResponse("instrument base asset missing"),
            )?;
            let quote_asset = pair.get("quote").and_then(Value::as_str).ok_or(
                KrakenPublicError::InvalidResponse("instrument quote asset missing"),
            )?;

            let precision = |field: &'static str| -> Result<Option<u32>, KrakenPublicError> {
                match pair.get(field) {
                    None | Some(Value::Null) => Ok(None),
                    Some(value) => {
                        let raw = value.as_u64().ok_or(KrakenPublicError::InvalidResponse(
                            "instrument precision is invalid",
                        ))?;
                        Ok(Some(u32::try_from(raw).map_err(|_| {
                            KrakenPublicError::InvalidResponse("instrument precision out of range")
                        })?))
                    }
                }
            };

            Ok(InstrumentPair {
                symbol: symbol.to_owned(),
                base_asset: base_asset.to_owned(),
                quote_asset: quote_asset.to_owned(),
                status: pair
                    .get("status")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned),
                price_precision: precision("price_precision")?,
                quantity_precision: precision("qty_precision")?,
                price_increment: optional_decimal(pair, "price_increment")?,
                quantity_increment: optional_decimal(pair, "qty_increment")?,
                minimum_quantity: optional_decimal(pair, "qty_min")?,
                minimum_cost: optional_decimal(pair, "cost_min")?,
            })
        })
        .collect::<Result<Vec<_>, KrakenPublicError>>()?;

    Ok(Some(parsed))
}

pub(crate) fn parse_ticker(
    result: &Value,
    received_at_ms: i64,
) -> Result<Ticker, KrakenPublicError> {
    let (pair_key, value) = pair_result(result)?;
    Ok(Ticker {
        pair_key: pair_key.to_owned(),
        ask: array_decimal(value, "a", 0)?,
        bid: array_decimal(value, "b", 0)?,
        last: array_decimal(value, "c", 0)?,
        volume_today: array_decimal(value, "v", 0)?,
        volume_24h: array_decimal(value, "v", 1)?,
        high_24h: array_decimal(value, "h", 1)?,
        low_24h: array_decimal(value, "l", 1)?,
        open_today: decimal_value(
            value
                .get("o")
                .ok_or(KrakenPublicError::InvalidResponse("ticker open is missing"))?,
        )?,
        received_at_ms,
    })
}

fn timestamp(value: &Value) -> Result<i64, KrakenPublicError> {
    match value {
        Value::Number(number) => number
            .as_i64()
            .ok_or(KrakenPublicError::InvalidResponse("timestamp out of range")),
        Value::String(text) => text
            .parse::<i64>()
            .map_err(|_| KrakenPublicError::InvalidResponse("timestamp invalid")),
        _ => Err(KrakenPublicError::InvalidResponse(
            "timestamp has invalid type",
        )),
    }
}

pub(crate) fn parse_ohlc(result: &Value) -> Result<OhlcSnapshot, KrakenPublicError> {
    let (pair_key, values) = pair_result(result)?;
    let rows = values.as_array().ok_or(KrakenPublicError::InvalidResponse(
        "OHLC candles must be an array",
    ))?;
    let mut candles = Vec::with_capacity(rows.len());

    for (index, row) in rows.iter().enumerate() {
        let fields = row.as_array().ok_or(KrakenPublicError::InvalidResponse(
            "OHLC row must be an array",
        ))?;
        if fields.len() < 8 {
            return Err(KrakenPublicError::InvalidResponse(
                "OHLC row has fewer than 8 fields",
            ));
        }
        let trade_count = fields[7]
            .as_u64()
            .or_else(|| {
                fields[7]
                    .as_str()
                    .and_then(|value| value.parse::<u64>().ok())
            })
            .ok_or(KrakenPublicError::InvalidResponse(
                "OHLC trade count invalid",
            ))?;
        candles.push(OhlcCandle {
            open_time_seconds: timestamp(&fields[0])?,
            open: decimal_value(&fields[1])?,
            high: decimal_value(&fields[2])?,
            low: decimal_value(&fields[3])?,
            close: decimal_value(&fields[4])?,
            vwap: decimal_value(&fields[5])?,
            volume: decimal_value(&fields[6])?,
            trade_count,
            is_current_interval: index + 1 == rows.len(),
        });
    }

    let last_cursor = result
        .get("last")
        .map(|value| match value {
            Value::String(text) => Ok(text.clone()),
            Value::Number(number) => Ok(number.to_string()),
            _ => Err(KrakenPublicError::InvalidResponse(
                "OHLC cursor has invalid type",
            )),
        })
        .transpose()?;

    Ok(OhlcSnapshot {
        pair_key: pair_key.to_owned(),
        last_cursor,
        candles,
    })
}

fn parse_book_side(value: &Value) -> Result<Vec<BookLevel>, KrakenPublicError> {
    let rows = value.as_array().ok_or(KrakenPublicError::InvalidResponse(
        "order-book side must be an array",
    ))?;
    rows.iter()
        .map(|row| {
            let fields = row.as_array().ok_or(KrakenPublicError::InvalidResponse(
                "order-book level must be an array",
            ))?;
            if fields.len() < 3 {
                return Err(KrakenPublicError::InvalidResponse(
                    "order-book level has fewer than 3 fields",
                ));
            }
            Ok(BookLevel {
                price: decimal_value(&fields[0])?,
                quantity: decimal_value(&fields[1])?,
                timestamp_seconds: timestamp(&fields[2])?,
            })
        })
        .collect()
}

pub(crate) fn parse_order_book(
    result: &Value,
    received_at_ms: i64,
) -> Result<OrderBook, KrakenPublicError> {
    let (pair_key, value) = pair_result(result)?;
    let bids = parse_book_side(value.get("bids").ok_or(KrakenPublicError::InvalidResponse(
        "order-book bids missing",
    ))?)?;
    let asks = parse_book_side(value.get("asks").ok_or(KrakenPublicError::InvalidResponse(
        "order-book asks missing",
    ))?)?;
    Ok(OrderBook {
        pair_key: pair_key.to_owned(),
        bids,
        asks,
        received_at_ms,
    })
}

pub(crate) fn parse_websocket_ticker(
    message: &Value,
    received_at_ms: i64,
) -> Result<Vec<TickerUpdate>, KrakenPublicError> {
    if message.get("success").and_then(Value::as_bool) == Some(false) {
        let error = message
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Kraken rejected the public WebSocket subscription");
        return Err(KrakenPublicError::Api(vec![error.to_owned()]));
    }
    if message.get("channel").and_then(Value::as_str) != Some("ticker") {
        return Ok(Vec::new());
    }

    let data = message
        .get("data")
        .and_then(Value::as_array)
        .filter(|items| !items.is_empty())
        .ok_or(KrakenPublicError::InvalidResponse(
            "ticker event has no data array",
        ))?;
    let event_kind = match message.get("type").and_then(Value::as_str) {
        Some("snapshot") => TickerEventKind::Snapshot,
        Some("update") => TickerEventKind::Update,
        _ => {
            return Err(KrakenPublicError::InvalidResponse(
                "unknown ticker event type",
            ));
        }
    };

    data.iter()
        .map(|item| {
            let symbol = item.get("symbol").and_then(Value::as_str).ok_or(
                KrakenPublicError::InvalidResponse("ticker event has no symbol"),
            )?;
            Ok(TickerUpdate {
                symbol: symbol.to_owned(),
                source_timestamp: item
                    .get("timestamp")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned),
                event_kind,
                bid: optional_decimal(item, "bid")?,
                bid_quantity: optional_decimal(item, "bid_qty")?,
                ask: optional_decimal(item, "ask")?,
                ask_quantity: optional_decimal(item, "ask_qty")?,
                last: optional_decimal(item, "last")?,
                volume_24h: optional_decimal(item, "volume")?,
                vwap_24h: optional_decimal(item, "vwap")?,
                low_24h: optional_decimal(item, "low")?,
                high_24h: optional_decimal(item, "high")?,
                change_24h: optional_decimal(item, "change")?,
                change_percent_24h: optional_decimal(item, "change_pct")?,
                received_at_ms,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{
        parse_asset_pairs, parse_ohlc, parse_order_book, parse_ticker, parse_websocket_ticker,
    };
    use crate::models::TickerEventKind;
    use serde_json::json;

    #[test]
    fn parses_public_instrument_v2_snapshot() {
        let message = json!({
            "channel": "instrument",
            "type": "snapshot",
            "data": {
                "assets": [],
                "pairs": [{
                    "symbol": "BTC/USD",
                    "base": "BTC",
                    "quote": "USD",
                    "status": "online",
                    "price_precision": 1,
                    "qty_precision": 8,
                    "price_increment": 0.1,
                    "qty_increment": 0.00000001,
                    "qty_min": 0.00005,
                    "cost_min": 0.5
                }]
            }
        });
        let catalogue = super::parse_instrument_catalogue(&message)
            .expect("instrument snapshot valid")
            .expect("instrument snapshot message");
        assert_eq!(catalogue.len(), 1);
        assert_eq!(catalogue[0].symbol, "BTC/USD");
        assert_eq!(catalogue[0].base_asset, "BTC");
        assert_eq!(
            catalogue[0]
                .price_increment
                .expect("price increment")
                .to_string(),
            "0.1"
        );
        assert_eq!(
            catalogue[0]
                .minimum_quantity
                .expect("minimum quantity")
                .to_string(),
            "0.00005"
        );
    }

    #[test]
    fn parses_ticker_decimal_strings_exactly() {
        let result = json!({
            "XXBTZUSD": {
                "a": ["8466.90000", "1", "1.000"],
                "b": ["8464.10000", "1", "1.000"],
                "c": ["8464.50000", "0.21"],
                "v": ["3171.04", "5795.97"],
                "h": ["8746", "8841.3"],
                "l": ["8350", "8350"],
                "o": "8740"
            }
        });
        let ticker = parse_ticker(&result, 123).expect("ticker valid");
        assert_eq!(ticker.ask.to_string(), "8466.9");
        assert_eq!(ticker.bid.to_string(), "8464.1");
        assert_eq!(ticker.volume_24h.to_string(), "5795.97");
    }

    #[test]
    fn parses_pair_catalogue_constraints() {
        let result = json!({
            "XXBTZUSD": {
                "altname": "XBTUSD", "wsname": "XBT/USD",
                "base": "XXBT", "quote": "ZUSD",
                "pair_decimals": 1, "lot_decimals": 8,
                "ordermin": "0.00005", "costmin": "0.50", "status": "online"
            }
        });
        let pairs = parse_asset_pairs(&result).expect("catalogue valid");
        assert_eq!(pairs[0].websocket_name.as_deref(), Some("XBT/USD"));
        assert_eq!(
            pairs[0]
                .minimum_order_volume
                .expect("order minimum")
                .to_string(),
            "0.00005"
        );
    }

    #[test]
    fn marks_last_ohlc_row_as_current_interval() {
        let result = json!({
            "XXBTZUSD": [
                [1700000000, "100", "105", "99", "103", "102", "12.5", 42],
                [1700000060, "103", "106", "102", "104", "104", "4.5", 9]
            ],
            "last": "1700000120000000000"
        });
        let parsed = parse_ohlc(&result).expect("OHLC valid");
        assert!(!parsed.candles[0].is_current_interval);
        assert!(parsed.candles[1].is_current_interval);
        assert_eq!(parsed.last_cursor.as_deref(), Some("1700000120000000000"));
    }

    #[test]
    fn parses_order_book() {
        let result = json!({
            "XXBTZUSD": {
                "asks": [["101.25", "2.5", 1700000001]],
                "bids": [["101.00", "3.0", 1700000000]]
            }
        });
        let book = parse_order_book(&result, 200).expect("book valid");
        assert_eq!(book.asks[0].price.to_string(), "101.25");
        assert_eq!(book.bids[0].quantity.to_string(), "3");
    }

    #[test]
    fn parses_public_websocket_ticker_snapshot() {
        let message = json!({
            "channel": "ticker", "type": "snapshot",
            "data": [
                {
                    "symbol": "BTC/USD", "timestamp": "2026-12-04T00:00:00.000000Z", "bid": 100.125, "bid_qty": 1.25,
                    "ask": 100.250, "ask_qty": 2.5, "last": 100.2,
                    "volume": 125.1, "vwap": 99.9, "low": 90.0, "high": 110.0,
                    "change": 0.2, "change_pct": 0.2
                },
                {"symbol": "ETH/USD", "timestamp": "2026-12-04T00:00:00.000000Z", "bid": 10.25}
            ]
        });
        let updates = parse_websocket_ticker(&message, 500).expect("valid ws message");
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].event_kind, TickerEventKind::Snapshot);
        assert_eq!(
            updates[0].source_timestamp.as_deref(),
            Some("2026-12-04T00:00:00.000000Z")
        );
        assert_eq!(updates[0].bid.expect("bid").to_string(), "100.125");
        assert_eq!(updates[0].ask.expect("ask").to_string(), "100.25");
        assert_eq!(updates[1].symbol, "ETH/USD");
        assert_eq!(updates[1].bid.expect("bid").to_string(), "10.25");

        let pong = json!({"method": "pong", "req_id": 2});
        assert!(
            parse_websocket_ticker(&pong, 500)
                .expect("pong is control traffic")
                .is_empty()
        );
    }
}
