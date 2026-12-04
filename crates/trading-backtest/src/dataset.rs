use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::ops::Range;
use std::str::FromStr;
use trading_analytics::{OhlcvBar, validate_bars};
use trading_domain::{Decimal, InstrumentId};

pub const MAX_CSV_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_DATASET_BARS: usize = 2_000_000;
const SCHEMA_VERSION: &str = "ohlcv-v1";
const BASIS_POINTS: usize = 10_000;

/// Immutable provenance for a canonicalized OHLCV dataset.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DatasetManifest {
    dataset_id: String,
    schema_version: String,
    instrument: InstrumentId,
    bar_interval_ms: i64,
    start_ms: i64,
    end_ms: i64,
    bar_count: usize,
    sha256: String,
}

impl DatasetManifest {
    pub fn dataset_id(&self) -> &str {
        &self.dataset_id
    }
    pub fn schema_version(&self) -> &str {
        &self.schema_version
    }
    pub fn instrument(&self) -> &InstrumentId {
        &self.instrument
    }
    pub const fn bar_interval_ms(&self) -> i64 {
        self.bar_interval_ms
    }
    pub const fn start_ms(&self) -> i64 {
        self.start_ms
    }
    pub const fn end_ms(&self) -> i64 {
        self.end_ms
    }
    pub const fn bar_count(&self) -> usize {
        self.bar_count
    }
    pub fn sha256(&self) -> &str {
        &self.sha256
    }
}

/// Dataset bars and their manifest cannot be mutated after construction.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrozenDataset {
    manifest: DatasetManifest,
    bars: Vec<OhlcvBar>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DatasetError {
    InvalidDatasetId,
    InvalidInterval,
    InvalidBars,
    IrregularTimestamps,
    HashMismatch,
    InvalidCsvHeader,
    InvalidCsvRow,
    CsvTooLarge,
    TooManyBars,
    InvalidSplit,
    ArithmeticOverflow,
}

impl std::fmt::Display for DatasetError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidDatasetId => formatter.write_str("dataset id was invalid"),
            Self::InvalidInterval => formatter.write_str("bar interval was invalid"),
            Self::InvalidBars => formatter.write_str("dataset bars were invalid"),
            Self::IrregularTimestamps => formatter.write_str("bar timestamps were irregular"),
            Self::HashMismatch => formatter.write_str("frozen dataset hash did not match"),
            Self::InvalidCsvHeader => formatter.write_str("OHLCV CSV header was invalid"),
            Self::InvalidCsvRow => formatter.write_str("OHLCV CSV row was invalid"),
            Self::CsvTooLarge => formatter.write_str("OHLCV CSV exceeded the size limit"),
            Self::TooManyBars => formatter.write_str("dataset exceeded the bar limit"),
            Self::InvalidSplit => formatter.write_str("requested split was invalid"),
            Self::ArithmeticOverflow => formatter.write_str("dataset arithmetic overflowed"),
        }
    }
}

impl std::error::Error for DatasetError {}

impl FrozenDataset {
    pub fn freeze(
        dataset_id: impl Into<String>,
        instrument: InstrumentId,
        bar_interval_ms: i64,
        bars: Vec<OhlcvBar>,
    ) -> Result<Self, DatasetError> {
        let dataset_id = dataset_id.into();
        if dataset_id.is_empty()
            || dataset_id.len() > 48
            || !dataset_id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        {
            return Err(DatasetError::InvalidDatasetId);
        }
        if bar_interval_ms <= 0 {
            return Err(DatasetError::InvalidInterval);
        }
        if bars.is_empty() {
            return Err(DatasetError::InvalidBars);
        }
        if bars.len() > MAX_DATASET_BARS {
            return Err(DatasetError::TooManyBars);
        }
        validate_bars(&bars).map_err(|_| DatasetError::InvalidBars)?;

        for (index, bar) in bars.iter().enumerate() {
            if index > 0 {
                let delta = bar
                    .timestamp_ms
                    .checked_sub(bars[index - 1].timestamp_ms)
                    .ok_or(DatasetError::ArithmeticOverflow)?;
                if delta != bar_interval_ms {
                    return Err(DatasetError::IrregularTimestamps);
                }
            }
        }

        let first = bars.first().ok_or(DatasetError::InvalidBars)?;
        let last = bars.last().ok_or(DatasetError::InvalidBars)?;
        let sha256 = calculate_hash(
            &dataset_id,
            &instrument,
            bar_interval_ms,
            first.timestamp_ms,
            last.timestamp_ms,
            &bars,
        )?;
        let manifest = DatasetManifest {
            dataset_id,
            schema_version: SCHEMA_VERSION.to_owned(),
            instrument,
            bar_interval_ms,
            start_ms: first.timestamp_ms,
            end_ms: last.timestamp_ms,
            bar_count: bars.len(),
            sha256,
        };
        Ok(Self { manifest, bars })
    }

    pub fn manifest(&self) -> &DatasetManifest {
        &self.manifest
    }
    pub fn bars(&self) -> &[OhlcvBar] {
        &self.bars
    }

    /// Recompute the canonical hash before a replay or experiment.
    pub fn verify_integrity(&self) -> Result<(), DatasetError> {
        let first = self.bars.first().ok_or(DatasetError::InvalidBars)?;
        let last = self.bars.last().ok_or(DatasetError::InvalidBars)?;
        if self.manifest.schema_version != SCHEMA_VERSION
            || self.manifest.bar_count != self.bars.len()
            || self.manifest.start_ms != first.timestamp_ms
            || self.manifest.end_ms != last.timestamp_ms
        {
            return Err(DatasetError::HashMismatch);
        }
        let actual = calculate_hash(
            &self.manifest.dataset_id,
            &self.manifest.instrument,
            self.manifest.bar_interval_ms,
            first.timestamp_ms,
            last.timestamp_ms,
            &self.bars,
        )?;
        if actual == self.manifest.sha256 {
            Ok(())
        } else {
            Err(DatasetError::HashMismatch)
        }
    }
}

fn calculate_hash(
    dataset_id: &str,
    instrument: &InstrumentId,
    interval_ms: i64,
    start_ms: i64,
    end_ms: i64,
    bars: &[OhlcvBar],
) -> Result<String, DatasetError> {
    // Stream canonical records into the digest rather than allocating a second
    // string proportional to the full dataset size.
    let mut hasher = Sha256::new();
    let metadata = [
        format!("schema={SCHEMA_VERSION}\n"),
        format!("dataset_id={dataset_id}\n"),
        format!("venue={:?}\n", instrument.venue()),
        format!("symbol={}\n", instrument.symbol()),
        format!("base={}\n", instrument.base()),
        format!("quote={}\n", instrument.quote()),
        format!("interval_ms={interval_ms}\n"),
        format!("start_ms={start_ms}\n"),
        format!("end_ms={end_ms}\n"),
        format!("bar_count={}\n", bars.len()),
    ];
    for line in metadata {
        hasher.update(line.as_bytes());
    }
    for bar in bars {
        let row = format!(
            "{},{},{},{},{},{}\n",
            bar.timestamp_ms, bar.open, bar.high, bar.low, bar.close, bar.volume,
        );
        hasher.update(row.as_bytes());
    }
    let digest = hasher.finalize();
    let mut output = String::with_capacity(64);
    for byte in digest {
        write!(&mut output, "{byte:02x}").map_err(|_| DatasetError::ArithmeticOverflow)?;
    }
    Ok(output)
}

/// Parse a deliberately strict CSV contract. The input is already bounded by
/// MAX_CSV_BYTES at the I/O boundary; no implicit timezone or float parsing occurs.
pub fn parse_ohlcv_csv(input: &str) -> Result<Vec<OhlcvBar>, DatasetError> {
    if input.len() > MAX_CSV_BYTES {
        return Err(DatasetError::CsvTooLarge);
    }
    let mut lines = input.lines();
    let header = lines
        .next()
        .ok_or(DatasetError::InvalidCsvHeader)?
        .trim_end_matches('\r')
        .trim();
    if header != "timestamp_ms,open,high,low,close,volume" {
        return Err(DatasetError::InvalidCsvHeader);
    }

    let mut bars = Vec::new();
    for line in lines {
        let line = line.trim_end_matches('\r').trim();
        if line.is_empty() {
            continue;
        }
        if bars.len() >= MAX_DATASET_BARS {
            return Err(DatasetError::TooManyBars);
        }
        let fields = line.split(',').map(str::trim).collect::<Vec<_>>();
        if fields.len() != 6 {
            return Err(DatasetError::InvalidCsvRow);
        }
        let timestamp_ms = fields[0]
            .parse::<i64>()
            .map_err(|_| DatasetError::InvalidCsvRow)?;
        let open = Decimal::from_str(fields[1]).map_err(|_| DatasetError::InvalidCsvRow)?;
        let high = Decimal::from_str(fields[2]).map_err(|_| DatasetError::InvalidCsvRow)?;
        let low = Decimal::from_str(fields[3]).map_err(|_| DatasetError::InvalidCsvRow)?;
        let close = Decimal::from_str(fields[4]).map_err(|_| DatasetError::InvalidCsvRow)?;
        let volume = Decimal::from_str(fields[5]).map_err(|_| DatasetError::InvalidCsvRow)?;
        let bar = OhlcvBar::new(timestamp_ms, open, high, low, close, volume)
            .map_err(|_| DatasetError::InvalidCsvRow)?;
        bars.push(bar);
    }
    if bars.is_empty() {
        return Err(DatasetError::InvalidBars);
    }
    Ok(bars)
}

/// Non-overlapping chronological train/validation/test partitions.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChronologicalSplit {
    train: Range<usize>,
    validation: Range<usize>,
    test: Range<usize>,
}

impl ChronologicalSplit {
    pub fn new(
        bar_count: usize,
        train_bps: u16,
        validation_bps: u16,
    ) -> Result<Self, DatasetError> {
        if bar_count < 3
            || train_bps == 0
            || validation_bps == 0
            || u32::from(train_bps) + u32::from(validation_bps) >= 10_000
        {
            return Err(DatasetError::InvalidSplit);
        }
        let train_end = bar_count
            .checked_mul(usize::from(train_bps))
            .ok_or(DatasetError::ArithmeticOverflow)?
            / BASIS_POINTS;
        let validation_count = bar_count
            .checked_mul(usize::from(validation_bps))
            .ok_or(DatasetError::ArithmeticOverflow)?
            / BASIS_POINTS;
        let validation_end = train_end
            .checked_add(validation_count)
            .ok_or(DatasetError::ArithmeticOverflow)?;
        if train_end == 0 || validation_count == 0 || validation_end >= bar_count {
            return Err(DatasetError::InvalidSplit);
        }
        Ok(Self {
            train: 0..train_end,
            validation: train_end..validation_end,
            test: validation_end..bar_count,
        })
    }

    pub fn train(&self) -> Range<usize> {
        self.train.clone()
    }
    pub fn validation(&self) -> Range<usize> {
        self.validation.clone()
    }
    pub fn test(&self) -> Range<usize> {
        self.test.clone()
    }
}

/// A walk-forward test window uses all preceding bars only as indicator warm-up.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WalkForwardWindow {
    test_start: usize,
    test_end: usize,
}

impl WalkForwardWindow {
    pub const fn test_start(&self) -> usize {
        self.test_start
    }
    pub const fn test_end(&self) -> usize {
        self.test_end
    }
}

pub fn walk_forward_windows(
    bar_count: usize,
    warmup_bars: usize,
    test_bars: usize,
    step_bars: usize,
) -> Result<Vec<WalkForwardWindow>, DatasetError> {
    // Test windows must not overlap: each window restarts cash, so a step
    // smaller than the test window would double-count the same trades.
    if warmup_bars == 0
        || test_bars == 0
        || step_bars == 0
        || step_bars < test_bars
        || warmup_bars >= bar_count
    {
        return Err(DatasetError::InvalidSplit);
    }
    let mut windows = Vec::new();
    let mut start = warmup_bars;
    while let Some(end) = start.checked_add(test_bars) {
        if end > bar_count {
            break;
        }
        windows.push(WalkForwardWindow {
            test_start: start,
            test_end: end,
        });
        start = start
            .checked_add(step_bars)
            .ok_or(DatasetError::ArithmeticOverflow)?;
        if windows.len() > 10_000 {
            return Err(DatasetError::InvalidSplit);
        }
    }
    if windows.is_empty() {
        return Err(DatasetError::InvalidSplit);
    }
    Ok(windows)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used)]

    use super::{
        ChronologicalSplit, DatasetError, FrozenDataset, parse_ohlcv_csv, walk_forward_windows,
    };
    use std::str::FromStr;
    use trading_analytics::OhlcvBar;
    use trading_domain::{Decimal, InstrumentId, Venue};

    fn d(value: &str) -> Decimal {
        Decimal::from_str(value).expect("decimal fixture")
    }
    fn instrument() -> InstrumentId {
        InstrumentId::new(Venue::Kraken, "BTC/USD", "BTC", "USD").expect("instrument")
    }
    fn bars(count: i64) -> Vec<OhlcvBar> {
        (1..=count)
            .map(|n| {
                OhlcvBar::new(n * 60_000, d("100"), d("102"), d("99"), d("101"), d("5"))
                    .expect("bar")
            })
            .collect()
    }

    #[test]
    fn frozen_dataset_hash_is_stable_and_bound_to_metadata() {
        let data =
            FrozenDataset::freeze("fixture-v1", instrument(), 60_000, bars(4)).expect("freeze");
        assert!(data.verify_integrity().is_ok());
        let different =
            FrozenDataset::freeze("fixture-v2", instrument(), 60_000, bars(4)).expect("freeze");
        assert_ne!(data.manifest().sha256(), different.manifest().sha256());
        assert_eq!(data.manifest().bar_count(), 4);
    }

    #[test]
    fn rejects_gaps_and_invalid_csv_rows() {
        let mut irregular = bars(4);
        irregular[2].timestamp_ms += 120_000;
        irregular[3].timestamp_ms += 120_000;
        assert_eq!(
            FrozenDataset::freeze("fixture", instrument(), 60_000, irregular).err(),
            Some(DatasetError::IrregularTimestamps),
        );
        assert!(
            parse_ohlcv_csv("timestamp_ms,open,high,low,close,volume\n1,1,0.5,0.2,1,3\n").is_err()
        );
    }

    #[test]
    fn parses_exact_csv_and_chronological_splits_do_not_overlap() {
        let csv = "timestamp_ms,open,high,low,close,volume\n60000,100,102,99,101,5\n120000,101,103,100,102,6\n180000,102,104,101,103,7\n240000,103,105,102,104,8\n300000,104,106,103,105,9\n";
        let parsed = parse_ohlcv_csv(csv).expect("csv");
        assert_eq!(parsed.len(), 5);
        let split = ChronologicalSplit::new(100, 6_000, 2_000).expect("split");
        assert_eq!(split.train(), 0..60);
        assert_eq!(split.validation(), 60..80);
        assert_eq!(split.test(), 80..100);
        assert_eq!(
            walk_forward_windows(100, 40, 20, 20)
                .expect("windows")
                .len(),
            3
        );
    }
}
