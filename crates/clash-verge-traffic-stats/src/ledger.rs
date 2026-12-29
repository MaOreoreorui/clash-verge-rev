use crate::error::{Error, Result};
use crate::model::{
    ConnectionSnapshot, TrafficDayRow, TrafficPairRow, TrafficReport, TrafficSeries, TrafficSeriesPoint,
    TrafficSeriesQuery, TrafficSeriesScope, TrafficTopRow,
};
use chrono::{Days, Local, NaiveDate, TimeZone as _, Timelike as _};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

const DATE_FORMAT: &str = "%Y-%m-%d";
const ACTIVE_FILE: &str = "active.json";
const MAX_REPORT_DAYS: u32 = 366;
const UNKNOWN_PROCESS: &str = "unknown";
const UNKNOWN_HOST: &str = "unknown";
const DIRECT_CHAIN: &str = "DIRECT";
const MAX_PROCESS_ROWS: usize = 50;
const MAX_HOST_ROWS: usize = 30;
const MAX_PAIR_ROWS: usize = 60;
const RATIO_SCALE: u64 = 1_000;
const MAX_RATIO: u64 = 100_000;
const RATIO_MARKER: &str = "倍率";
const SECONDS_PER_HOUR: i64 = 3_600;

type PairKey = (String, String);
type DayRow = (String, String, u64, u64);
type HourRow = (String, String, u8, u64, u64);
type DayTable = BTreeMap<PairKey, Amount>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Amount {
    upload: u64,
    download: u64,
    converted_upload: u64,
    converted_download: u64,
}

impl Amount {
    const fn total(self) -> u64 {
        self.upload.saturating_add(self.download)
    }

    const fn add(&mut self, upload: u64, download: u64) {
        self.upload = self.upload.saturating_add(upload);
        self.download = self.download.saturating_add(download);
    }

    const fn add_converted(&mut self, upload: u64, download: u64) {
        self.converted_upload = self.converted_upload.saturating_add(upload);
        self.converted_download = self.converted_download.saturating_add(download);
    }

    const fn merge(&mut self, other: Self) {
        self.upload = self.upload.saturating_add(other.upload);
        self.download = self.download.saturating_add(other.download);
        self.converted_upload = self.converted_upload.saturating_add(other.converted_upload);
        self.converted_download = self.converted_download.saturating_add(other.converted_download);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct SeenConnection {
    upload: u64,
    download: u64,
}

#[derive(Serialize, Deserialize)]
struct DayFile {
    rows: Vec<DayRow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    converted: Vec<DayRow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hourly: Vec<HourRow>,
}

#[derive(Serialize, Deserialize)]
struct ActiveFile {
    connections: Vec<(String, u64, u64)>,
}

pub struct TrafficLedger {
    directory: PathBuf,
    days: BTreeMap<NaiveDate, DayTable>,
    hourly: BTreeMap<(NaiveDate, u8), DayTable>,
    dirty_days: BTreeSet<NaiveDate>,
    seen: HashMap<String, SeenConnection>,
    seen_dirty: bool,
    process_names_available: bool,
    sampled_at: i64,
}

impl TrafficLedger {
    pub fn open(directory: impl AsRef<Path>) -> Result<Self> {
        let directory = directory.as_ref().to_path_buf();
        fs::create_dir_all(&directory)?;
        let mut ledger = Self {
            directory,
            days: BTreeMap::new(),
            hourly: BTreeMap::new(),
            dirty_days: BTreeSet::new(),
            seen: HashMap::new(),
            seen_dirty: false,
            process_names_available: false,
            sampled_at: 0,
        };
        ledger.load_days();
        ledger.load_seen();
        Ok(ledger)
    }

    pub fn record(&mut self, date: NaiveDate, timestamp: i64, connections: &[ConnectionSnapshot]) {
        self.sampled_at = timestamp;
        let hour = local_hour(timestamp);
        let mut next_seen = HashMap::with_capacity(connections.len());
        let mut recorded = Amount::default();

        for connection in connections {
            if is_direct(&connection.chains) {
                continue;
            }

            let process = normalize_process(&connection.process);
            let host = normalize_host(&connection.host, &connection.destination_ip);
            let previous = self.seen.get(&connection.id).copied().unwrap_or_default();
            let upload_delta = connection.upload.saturating_sub(previous.upload);
            let download_delta = connection.download.saturating_sub(previous.download);

            next_seen.insert(
                connection.id.clone(),
                SeenConnection {
                    upload: previous.upload.max(connection.upload),
                    download: previous.download.max(connection.download),
                },
            );

            if process != UNKNOWN_PROCESS {
                self.process_names_available = true;
            }
            if upload_delta == 0 && download_delta == 0 {
                continue;
            }

            let ratio = chain_ratio(&connection.chains);
            let key = (process, host);
            let amount = self.days.entry(date).or_default().entry(key.clone()).or_default();
            amount.add(upload_delta, download_delta);
            amount.add_converted(apply_ratio(upload_delta, ratio), apply_ratio(download_delta, ratio));
            self.hourly
                .entry((date, hour))
                .or_default()
                .entry(key)
                .or_default()
                .add(upload_delta, download_delta);
            recorded.add(upload_delta, download_delta);
        }

        if recorded.total() > 0 {
            self.dirty_days.insert(date);
        }
        if next_seen != self.seen {
            self.seen = next_seen;
            self.seen_dirty = true;
        }
    }

    pub fn flush(&mut self) -> Result<()> {
        let dates: Vec<NaiveDate> = self.dirty_days.iter().copied().collect();
        for date in dates {
            self.write_day(date)?;
            self.dirty_days.remove(&date);
        }
        if self.seen_dirty {
            self.write_seen()?;
            self.seen_dirty = false;
        }
        Ok(())
    }

    pub fn prune_before(&mut self, cutoff: NaiveDate) -> Result<()> {
        self.hourly.retain(|(date, _), _| *date >= cutoff);
        let expired: Vec<NaiveDate> = self.days.keys().copied().filter(|date| *date < cutoff).collect();
        for date in expired {
            self.days.remove(&date);
            self.dirty_days.remove(&date);
            let path = self.directory.join(format!("{}.json", date.format(DATE_FORMAT)));
            match fs::remove_file(path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(Error::Io(error)),
            }
        }
        Ok(())
    }

    pub fn report(&self, today: NaiveDate, days: u32, sample_interval_seconds: u64) -> TrafficReport {
        let days = days.clamp(1, MAX_REPORT_DAYS);
        let span = Days::new(u64::from(days - 1));
        let start = today.checked_sub_days(span).unwrap_or(today);

        let mut process_totals: HashMap<String, Amount> = HashMap::new();
        let mut host_totals: HashMap<String, Amount> = HashMap::new();
        let mut pair_totals: HashMap<PairKey, Amount> = HashMap::new();
        let mut daily = Vec::with_capacity(days as usize);
        let mut total = Amount::default();

        for offset in 0..days {
            let date = start + Days::new(u64::from(offset));
            let mut day_total = Amount::default();
            if let Some(table) = self.days.get(&date) {
                for ((process, host), amount) in table {
                    let amount = *amount;
                    day_total.merge(amount);
                    total.merge(amount);
                    process_totals.entry(process.clone()).or_default().merge(amount);
                    host_totals.entry(host.clone()).or_default().merge(amount);
                    pair_totals
                        .entry((process.clone(), host.clone()))
                        .or_default()
                        .merge(amount);
                }
            }
            daily.push(TrafficDayRow {
                date: date.format(DATE_FORMAT).to_string(),
                upload: day_total.upload,
                download: day_total.download,
                converted_upload: day_total.converted_upload,
                converted_download: day_total.converted_download,
            });
        }

        let mut processes: Vec<TrafficTopRow> = process_totals
            .into_iter()
            .map(|(name, amount)| TrafficTopRow {
                name,
                upload: amount.upload,
                download: amount.download,
                converted_upload: amount.converted_upload,
                converted_download: amount.converted_download,
            })
            .collect();
        processes.sort_by(|left, right| {
            right
                .upload
                .saturating_add(right.download)
                .cmp(&left.upload.saturating_add(left.download))
                .then_with(|| left.name.cmp(&right.name))
        });
        processes.truncate(MAX_PROCESS_ROWS);

        let mut hosts: Vec<TrafficTopRow> = host_totals
            .into_iter()
            .map(|(name, amount)| TrafficTopRow {
                name,
                upload: amount.upload,
                download: amount.download,
                converted_upload: amount.converted_upload,
                converted_download: amount.converted_download,
            })
            .collect();
        hosts.sort_by(|left, right| {
            right
                .upload
                .saturating_add(right.download)
                .cmp(&left.upload.saturating_add(left.download))
                .then_with(|| left.name.cmp(&right.name))
        });
        hosts.truncate(MAX_HOST_ROWS);

        let mut pairs: Vec<TrafficPairRow> = pair_totals
            .into_iter()
            .map(|((process, host), amount)| TrafficPairRow {
                process,
                host,
                upload: amount.upload,
                download: amount.download,
                converted_upload: amount.converted_upload,
                converted_download: amount.converted_download,
            })
            .collect();
        pairs.sort_by(|left, right| {
            right
                .upload
                .saturating_add(right.download)
                .cmp(&left.upload.saturating_add(left.download))
                .then_with(|| left.process.cmp(&right.process))
                .then_with(|| left.host.cmp(&right.host))
        });
        pairs.truncate(MAX_PAIR_ROWS);

        TrafficReport {
            days,
            start_date: start.format(DATE_FORMAT).to_string(),
            end_date: today.format(DATE_FORMAT).to_string(),
            upload: total.upload,
            download: total.download,
            converted_upload: total.converted_upload,
            converted_download: total.converted_download,
            processes,
            hosts,
            pairs,
            daily,
            sampled_at: self.sampled_at,
            process_names_available: self.process_names_available,
            sample_interval_seconds,
        }
    }

    pub fn series(&self, today: NaiveDate, days: u32, query: &TrafficSeriesQuery) -> TrafficSeries {
        let days = days.clamp(1, MAX_REPORT_DAYS);
        let (start, day_count, bucket_hours) = match query.scope {
            TrafficSeriesScope::Day => match NaiveDate::parse_from_str(query.name.trim(), DATE_FORMAT) {
                Ok(date) => (date, 1, 1),
                Err(_) => {
                    return TrafficSeries {
                        bucket_hours: 1,
                        points: Vec::new(),
                    };
                }
            },
            _ => {
                let start = today.checked_sub_days(Days::new(u64::from(days - 1))).unwrap_or(today);
                (start, days, bucket_hours_for(days))
            }
        };
        let buckets_per_day = 24 / bucket_hours;
        let mut points = Vec::with_capacity((day_count * buckets_per_day) as usize);
        for offset in 0..day_count {
            let date = start + Days::new(u64::from(offset));
            for bucket in 0..buckets_per_day {
                let first_hour = bucket * bucket_hours;
                let amount = self.bucket_amount(date, first_hour, bucket_hours, query);
                let start_time = local_timestamp(date, first_hour);
                points.push(TrafficSeriesPoint {
                    start: start_time,
                    end: start_time + i64::from(bucket_hours) * SECONDS_PER_HOUR,
                    upload: amount.upload,
                    download: amount.download,
                });
            }
        }
        TrafficSeries { bucket_hours, points }
    }

    fn bucket_amount(&self, date: NaiveDate, first_hour: u32, bucket_hours: u32, query: &TrafficSeriesQuery) -> Amount {
        let mut total = Amount::default();
        for hour in first_hour..first_hour.saturating_add(bucket_hours) {
            let Ok(hour) = u8::try_from(hour) else {
                continue;
            };
            let Some(table) = self.hourly.get(&(date, hour)) else {
                continue;
            };
            for ((process, host), amount) in table {
                if scope_matches(query, process, host) {
                    total.add(amount.upload, amount.download);
                }
            }
        }
        total
    }

    fn load_days(&mut self) {
        let Ok(entries) = fs::read_dir(&self.directory) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
                continue;
            }
            let Some(date) = path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .and_then(|stem| NaiveDate::parse_from_str(stem, DATE_FORMAT).ok())
            else {
                continue;
            };
            let Ok(bytes) = fs::read(&path) else {
                continue;
            };
            let Ok(file) = serde_json::from_slice::<DayFile>(&bytes) else {
                continue;
            };
            let table = self.days.entry(date).or_default();
            for (process, host, upload, download) in file.rows {
                table.entry((process, host)).or_default().add(upload, download);
            }
            let mut converted_keys = BTreeSet::new();
            for (process, host, upload, download) in file.converted {
                let key = (process, host);
                if let Some(amount) = table.get_mut(&key) {
                    amount.add_converted(upload, download);
                    converted_keys.insert(key);
                }
            }
            for (key, amount) in &mut *table {
                if !converted_keys.contains(key) {
                    amount.add_converted(amount.upload, amount.download);
                }
            }
            for (process, host, hour, upload, download) in file.hourly {
                self.hourly
                    .entry((date, hour))
                    .or_default()
                    .entry((process, host))
                    .or_default()
                    .add(upload, download);
            }
        }
    }

    fn load_seen(&mut self) {
        let path = self.directory.join(ACTIVE_FILE);
        let Ok(bytes) = fs::read(path) else {
            return;
        };
        let Ok(file) = serde_json::from_slice::<ActiveFile>(&bytes) else {
            return;
        };
        self.seen = file
            .connections
            .into_iter()
            .map(|(id, upload, download)| (id, SeenConnection { upload, download }))
            .collect();
    }

    fn write_day(&self, date: NaiveDate) -> Result<()> {
        let mut rows = Vec::new();
        let mut converted = Vec::new();
        if let Some(table) = self.days.get(&date) {
            for ((process, host), amount) in table {
                rows.push((process.clone(), host.clone(), amount.upload, amount.download));
                converted.push((
                    process.clone(),
                    host.clone(),
                    amount.converted_upload,
                    amount.converted_download,
                ));
            }
        }
        let mut hourly = Vec::new();
        for ((_, hour), table) in self.hourly.range((date, 0)..=(date, 23)) {
            for ((process, host), amount) in table {
                hourly.push((process.clone(), host.clone(), *hour, amount.upload, amount.download));
            }
        }
        let path = self.directory.join(format!("{}.json", date.format(DATE_FORMAT)));
        write_json_atomic(
            &path,
            &DayFile {
                rows,
                converted,
                hourly,
            },
        )
    }

    fn write_seen(&self) -> Result<()> {
        let mut connections: Vec<(String, u64, u64)> = self
            .seen
            .iter()
            .map(|(id, counted)| (id.clone(), counted.upload, counted.download))
            .collect();
        connections.sort_by(|left, right| left.0.cmp(&right.0));
        write_json_atomic(&self.directory.join(ACTIVE_FILE), &ActiveFile { connections })
    }
}

fn write_json_atomic(path: &Path, value: &impl Serialize) -> Result<()> {
    let staged = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec(value)?;
    fs::write(&staged, bytes)?;
    fs::rename(&staged, path)?;
    Ok(())
}

fn is_direct(chains: &[String]) -> bool {
    chains.iter().any(|chain| chain.eq_ignore_ascii_case(DIRECT_CHAIN))
}

fn chain_ratio(chains: &[String]) -> u64 {
    chains
        .iter()
        .find_map(|chain| parse_ratio(chain))
        .unwrap_or(RATIO_SCALE)
}

fn parse_ratio(name: &str) -> Option<u64> {
    if let Some(index) = name.find(RATIO_MARKER) {
        let rest = name[index + RATIO_MARKER.len()..]
            .trim_start_matches(|ch: char| ch.is_whitespace() || matches!(ch, ':' | '：' | '=' | '×' | 'x' | 'X'));
        if let Some(ratio) = parse_ratio_number(rest) {
            return Some(ratio);
        }
    }
    parse_ratio_suffix(name)
}

fn parse_ratio_number(text: &str) -> Option<u64> {
    let mut chars = text.chars().peekable();
    let mut integer = 0u64;
    let mut digits = 0u32;
    while let Some(&ch) = chars.peek() {
        let Some(value) = ch.to_digit(10) else {
            break;
        };
        chars.next();
        integer = integer.checked_mul(10)?.checked_add(u64::from(value))?;
        digits += 1;
    }
    if digits == 0 {
        return None;
    }
    let mut fraction = 0u64;
    let mut weight = 100u64;
    if chars.peek() == Some(&'.') {
        chars.next();
        while let Some(&ch) = chars.peek() {
            let Some(value) = ch.to_digit(10) else {
                break;
            };
            chars.next();
            if weight > 0 {
                fraction = fraction.checked_add(u64::from(value).checked_mul(weight)?)?;
                weight /= 10;
            }
        }
    }
    let ratio = integer.checked_mul(RATIO_SCALE)?.checked_add(fraction)?;
    (ratio <= MAX_RATIO).then_some(ratio)
}

fn parse_ratio_suffix(name: &str) -> Option<u64> {
    for (index, marker) in name.char_indices().rev() {
        if !matches!(marker, 'x' | 'X' | '×') {
            continue;
        }
        let rest = name[index + marker.len_utf8()..].trim_start();
        if !rest.is_empty() && !matches!(rest.chars().next(), Some(']' | ')' | '）' | '】')) {
            continue;
        }
        let prefix = name[..index].trim_end();
        let start = prefix
            .char_indices()
            .rev()
            .find(|(_, ch)| !(ch.is_ascii_digit() || *ch == '.'))
            .map_or(0, |(position, ch)| position + ch.len_utf8());
        let number = &prefix[start..];
        if number.is_empty() || !number.chars().any(|ch| ch.is_ascii_digit()) {
            continue;
        }
        let boundary = start == 0
            || !prefix[..start]
                .chars()
                .next_back()
                .is_some_and(|ch| ch.is_ascii_alphanumeric());
        if !boundary {
            continue;
        }
        if let Some(ratio) = parse_ratio_number(number) {
            return Some(ratio);
        }
    }
    None
}

fn apply_ratio(bytes: u64, ratio: u64) -> u64 {
    let scaled = u128::from(bytes) * u128::from(ratio);
    let rounded = (scaled + u128::from(RATIO_SCALE / 2)) / u128::from(RATIO_SCALE);
    u64::try_from(rounded).unwrap_or(u64::MAX)
}

const fn bucket_hours_for(days: u32) -> u32 {
    match days {
        0..=2 => 1,
        3..=10 => 3,
        11..=35 => 12,
        _ => 24,
    }
}

fn scope_matches(query: &TrafficSeriesQuery, process: &str, host: &str) -> bool {
    match query.scope {
        TrafficSeriesScope::Process => process == query.name,
        TrafficSeriesScope::Host => host == query.name,
        TrafficSeriesScope::Pair => {
            process == query.name && query.host.as_deref().is_none_or(|expected| expected == host)
        }
        TrafficSeriesScope::Day => true,
    }
}

fn local_hour(timestamp: i64) -> u8 {
    Local
        .timestamp_opt(timestamp, 0)
        .single()
        .and_then(|time| u8::try_from(time.hour()).ok())
        .unwrap_or_default()
}

fn local_timestamp(date: NaiveDate, hour: u32) -> i64 {
    let Some(naive) = date.and_hms_opt(hour, 0, 0) else {
        return 0;
    };
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map_or(0, |time| time.timestamp())
}

fn normalize_process(process: &str) -> String {
    let trimmed = process.trim();
    if trimmed.is_empty() {
        UNKNOWN_PROCESS.to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn normalize_host(host: &str, destination_ip: &str) -> String {
    let host = host.trim();
    if !host.is_empty() {
        return host.to_owned();
    }
    let ip = destination_ip.trim();
    if !ip.is_empty() {
        return ip.to_owned();
    }
    UNKNOWN_HOST.to_owned()
}

#[cfg(test)]
mod tests {
    use super::{apply_ratio, bucket_hours_for, parse_ratio};

    #[test]
    fn parses_node_multiplier_markers() {
        assert_eq!(parse_ratio("爱沙尼亚-EE-1-流量倍率:0.2"), Some(200));
        assert_eq!(parse_ratio("香港 倍率：1.25"), Some(1_250));
        assert_eq!(parse_ratio("日本 倍率 1"), Some(1_000));
        assert_eq!(parse_ratio("日本-TY 1.5x"), Some(1_500));
        assert_eq!(parse_ratio("美国-US [0.6X]"), Some(600));
        assert_eq!(parse_ratio("Proxy"), None);
        assert_eq!(parse_ratio("IPV6x"), None);
    }

    #[test]
    fn picks_bucket_sizes_by_range() {
        assert_eq!(bucket_hours_for(1), 1);
        assert_eq!(bucket_hours_for(2), 1);
        assert_eq!(bucket_hours_for(7), 3);
        assert_eq!(bucket_hours_for(30), 12);
        assert_eq!(bucket_hours_for(90), 24);
    }

    #[test]
    fn rounds_scaled_bytes() {
        assert_eq!(apply_ratio(100, 200), 20);
        assert_eq!(apply_ratio(1_000, 600), 600);
        assert_eq!(apply_ratio(1, 1_200), 1);
        assert_eq!(apply_ratio(u64::MAX, 200), 3_689_348_814_741_910_323);
    }
}
