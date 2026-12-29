use crate::error::{Error, Result};
use crate::model::{ConnectionSnapshot, TrafficDayRow, TrafficPairRow, TrafficReport, TrafficTopRow};
use chrono::{Days, NaiveDate};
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

type PairKey = (String, String);
type DayTable = BTreeMap<PairKey, Amount>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Amount {
    upload: u64,
    download: u64,
}

impl Amount {
    const fn total(self) -> u64 {
        self.upload.saturating_add(self.download)
    }

    const fn add(&mut self, upload: u64, download: u64) {
        self.upload = self.upload.saturating_add(upload);
        self.download = self.download.saturating_add(download);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct SeenConnection {
    upload: u64,
    download: u64,
}

#[derive(Serialize, Deserialize)]
struct DayFile {
    rows: Vec<(String, String, u64, u64)>,
}

#[derive(Serialize, Deserialize)]
struct ActiveFile {
    connections: Vec<(String, u64, u64)>,
}

pub struct TrafficLedger {
    directory: PathBuf,
    days: BTreeMap<NaiveDate, DayTable>,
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

            self.days
                .entry(date)
                .or_default()
                .entry((process, host))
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
                    day_total.add(amount.upload, amount.download);
                    total.add(amount.upload, amount.download);
                    process_totals
                        .entry(process.clone())
                        .or_default()
                        .add(amount.upload, amount.download);
                    host_totals
                        .entry(host.clone())
                        .or_default()
                        .add(amount.upload, amount.download);
                    pair_totals
                        .entry((process.clone(), host.clone()))
                        .or_default()
                        .add(amount.upload, amount.download);
                }
            }
            daily.push(TrafficDayRow {
                date: date.format(DATE_FORMAT).to_string(),
                upload: day_total.upload,
                download: day_total.download,
            });
        }

        let mut processes: Vec<TrafficTopRow> = process_totals
            .into_iter()
            .map(|(name, amount)| TrafficTopRow {
                name,
                upload: amount.upload,
                download: amount.download,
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
            processes,
            hosts,
            pairs,
            daily,
            sampled_at: self.sampled_at,
            process_names_available: self.process_names_available,
            sample_interval_seconds,
        }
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
        if let Some(table) = self.days.get(&date) {
            for ((process, host), amount) in table {
                rows.push((process.clone(), host.clone(), amount.upload, amount.download));
            }
        }
        let path = self.directory.join(format!("{}.json", date.format(DATE_FORMAT)));
        write_json_atomic(&path, &DayFile { rows })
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
