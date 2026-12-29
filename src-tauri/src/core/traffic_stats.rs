use crate::core::handle::Handle;
use crate::process::AsyncHandler;
use crate::singleton;
use crate::utils::dirs;
use anyhow::Result;
use chrono::Local;
use clash_verge_logging::{Type, logging};
use clash_verge_traffic_stats::{ConnectionSnapshot, TrafficLedger, TrafficReport, TrafficSeries, TrafficSeriesQuery};
use parking_lot::Mutex;
use std::time::{Duration, Instant};
use tauri_plugin_mihomo::models::Connection;

const SAMPLE_INTERVAL: Duration = Duration::from_secs(3);
const FLUSH_INTERVAL: Duration = Duration::from_secs(30);
const RETENTION_DAYS: u64 = 180;
const LOG_EVERY_FAILURES: u32 = 120;

struct State {
    ledger: TrafficLedger,
}

pub struct TrafficStats {
    state: Mutex<Option<State>>,
}

singleton!(TrafficStats, TRAFFIC_STATS);

impl TrafficStats {
    const fn new() -> Self {
        Self {
            state: Mutex::new(None),
        }
    }

    pub fn report(&self, days: u32) -> Option<TrafficReport> {
        let report = {
            let guard = self.state.lock();
            guard
                .as_ref()?
                .ledger
                .report(Local::now().date_naive(), days, SAMPLE_INTERVAL.as_secs())
        };
        Some(report)
    }

    pub fn series(&self, days: u32, query: &TrafficSeriesQuery) -> Option<TrafficSeries> {
        let series = {
            let guard = self.state.lock();
            guard.as_ref()?.ledger.series(Local::now().date_naive(), days, query)
        };
        Some(series)
    }

    async fn run(&self) {
        let mut last_flush = Instant::now();
        let mut failures: u32 = 0;
        loop {
            match self.sample_once().await {
                Ok(()) => failures = 0,
                Err(error) => {
                    if failures == 0 || failures.is_multiple_of(LOG_EVERY_FAILURES) {
                        logging!(debug, Type::Core, "traffic stats skipped a sample: {error:#}");
                    }
                    failures = failures.saturating_add(1);
                }
            }
            if last_flush.elapsed() >= FLUSH_INTERVAL {
                last_flush = Instant::now();
                self.flush();
            }
            tokio::time::sleep(SAMPLE_INTERVAL).await;
        }
    }

    async fn sample_once(&self) -> Result<()> {
        let connections = Handle::mihomo().get_connections().await?;
        let snapshots: Vec<ConnectionSnapshot> = connections
            .connections
            .unwrap_or_default()
            .iter()
            .map(connection_snapshot)
            .collect();
        let now = Local::now();
        {
            let mut guard = self.state.lock();
            if let Some(state) = guard.as_mut() {
                state.ledger.record(now.date_naive(), now.timestamp(), &snapshots);
            }
        }
        Ok(())
    }

    fn flush(&self) {
        let result = {
            let mut guard = self.state.lock();
            guard.as_mut().map(|state| state.ledger.flush())
        };
        if let Some(Err(error)) = result {
            logging!(warn, Type::Core, "failed to persist traffic stats: {error}");
        }
    }
}

fn connection_snapshot(connection: &Connection) -> ConnectionSnapshot {
    ConnectionSnapshot {
        id: connection.id.clone(),
        process: connection.metadata.process.clone(),
        host: connection.metadata.host.clone(),
        destination_ip: connection.metadata.destination_ip.clone(),
        upload: connection.upload,
        download: connection.download,
        chains: connection.chains.clone(),
    }
}

pub fn init() -> Result<()> {
    let directory = dirs::traffic_stats_dir()?;
    let mut ledger = TrafficLedger::open(&directory)?;
    let today = Local::now().date_naive();
    if let Some(cutoff) = today.checked_sub_days(chrono::Days::new(RETENTION_DAYS)) {
        ledger.prune_before(cutoff)?;
    }
    *TrafficStats::global().state.lock() = Some(State { ledger });
    AsyncHandler::spawn(|| async {
        TrafficStats::global().run().await;
    });
    Ok(())
}
