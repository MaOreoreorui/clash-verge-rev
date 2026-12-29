mod error;
mod ledger;
mod model;

pub use error::{Error, Result};
pub use ledger::TrafficLedger;
pub use model::{
    ConnectionSnapshot, TrafficDayRow, TrafficPairRow, TrafficReport, TrafficSeries, TrafficSeriesPoint,
    TrafficSeriesQuery, TrafficSeriesScope, TrafficTopRow,
};

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use std::fs;
    use std::path::PathBuf;

    fn temp_directory(name: &str) -> PathBuf {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let directory = std::env::temp_dir().join(format!(
            "clash-verge-traffic-stats-{name}-{}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap()
    }

    fn snapshot(
        id: &str,
        process: &str,
        host: &str,
        chains: &[&str],
        upload: u64,
        download: u64,
    ) -> ConnectionSnapshot {
        ConnectionSnapshot {
            id: id.to_owned(),
            process: process.to_owned(),
            host: host.to_owned(),
            destination_ip: "203.0.113.7".to_owned(),
            upload,
            download,
            chains: chains.iter().map(|chain| (*chain).to_owned()).collect(),
        }
    }

    #[test]
    fn counts_only_new_proxy_bytes() {
        let directory = temp_directory("deltas");
        let mut ledger = TrafficLedger::open(&directory).unwrap();
        let today = date(2026, 12, 29);
        let first = [
            snapshot("a", "chrome.exe", "www.youtube.com", &["PROXY", "HK"], 100, 1_000),
            snapshot("b", "", "", &["DIRECT"], 200, 2_000),
            snapshot("c", "", "", &["PROXY", "US"], 30, 2_000),
        ];

        ledger.record(today, 1_000, &first);
        let report = ledger.report(today, 1, 3);
        assert_eq!(report.upload, 130);
        assert_eq!(report.download, 3_000);
        assert!(report.process_names_available);
        let named = report
            .processes
            .iter()
            .find(|row| row.name == "chrome.exe")
            .expect("named process row");
        assert_eq!(named.download, 1_000);
        let unknown_row = report
            .processes
            .iter()
            .find(|row| row.name == "unknown")
            .expect("unknown process row");
        assert_eq!(unknown_row.download, 2_000);
        assert!(report.hosts.iter().any(|row| row.name == "203.0.113.7"));
        assert!(report.hosts.iter().all(|row| row.name != "unknown"));

        let second = [
            snapshot("a", "chrome.exe", "www.youtube.com", &["PROXY", "HK"], 150, 1_500),
            snapshot("b", "", "", &["DIRECT"], 250, 2_500),
            snapshot("c", "", "", &["PROXY", "US"], 30, 2_000),
        ];
        ledger.record(today, 1_003, &second);
        let report = ledger.report(today, 1, 3);
        assert_eq!(report.upload, 180);
        assert_eq!(report.download, 3_500);
        assert_eq!(report.sampled_at, 1_003);

        ledger.record(today, 1_006, &second);
        let report = ledger.report(today, 1, 3);
        assert_eq!(report.upload, 180);
        assert_eq!(report.download, 3_500);
    }

    #[test]
    fn persists_usage_and_resumes_connection_counters() {
        let directory = temp_directory("restart");
        let today = date(2026, 12, 29);
        {
            let mut ledger = TrafficLedger::open(&directory).unwrap();
            ledger.record(
                today,
                10,
                &[snapshot("a", "game.exe", "cdn.example.com", &["PROXY"], 10, 100)],
            );
            ledger.record(
                today,
                13,
                &[snapshot("a", "game.exe", "cdn.example.com", &["PROXY"], 15, 160)],
            );
            ledger.flush().unwrap();
            assert!(directory.join("2026-12-29.json").exists());
            assert!(directory.join("active.json").exists());
        }

        let mut reopened = TrafficLedger::open(&directory).unwrap();
        let report = reopened.report(today, 1, 3);
        assert_eq!(report.upload, 15);
        assert_eq!(report.download, 160);

        reopened.record(
            today,
            16,
            &[snapshot("a", "game.exe", "cdn.example.com", &["PROXY"], 20, 260)],
        );
        let report = reopened.report(today, 1, 3);
        assert_eq!(report.upload, 20);
        assert_eq!(report.download, 260);
    }

    #[test]
    fn aggregates_ranges_and_prunes_expired_days() {
        let directory = temp_directory("ranges");
        let mut ledger = TrafficLedger::open(&directory).unwrap();
        let older = date(2026, 12, 20);
        let today = date(2026, 12, 29);
        ledger.record(
            older,
            1,
            &[snapshot("a", "chrome.exe", "a.example.com", &["PROXY"], 1, 10)],
        );
        ledger.record(
            today,
            2,
            &[snapshot("b", "steam.exe", "b.example.com", &["PROXY"], 2, 20)],
        );

        let week = ledger.report(today, 7, 3);
        assert_eq!(week.days, 7);
        assert_eq!(week.start_date, "2026-12-23");
        assert_eq!(week.end_date, "2026-12-29");
        assert_eq!(week.daily.len(), 7);
        assert_eq!((week.upload, week.download), (2, 20));
        assert_eq!(week.processes[0].name, "steam.exe");
        assert_eq!(week.processes.len(), 1);

        let month = ledger.report(today, 30, 3);
        assert_eq!((month.upload, month.download), (3, 30));
        assert_eq!(month.processes.len(), 2);
        assert_eq!(month.processes[0].name, "steam.exe");
        assert_eq!(month.pairs.len(), 2);

        ledger.flush().unwrap();
        ledger.prune_before(date(2026, 12, 25)).unwrap();
        assert!(!directory.join("2026-12-20.json").exists());
        assert!(directory.join("2026-12-29.json").exists());
        let report = ledger.report(today, 30, 3);
        assert_eq!((report.upload, report.download), (2, 20));
    }

    #[test]
    fn converts_usage_with_node_multiplier() {
        let directory = temp_directory("multiplier");
        let mut ledger = TrafficLedger::open(&directory).unwrap();
        let today = date(2026, 12, 29);
        let sample = [
            snapshot(
                "a",
                "chrome.exe",
                "www.youtube.com",
                &["爱沙尼亚-EE-1-流量倍率:0.2", "Proxy"],
                1_000,
                10_000,
            ),
            snapshot(
                "b",
                "chrome.exe",
                "www.youtube.com",
                &["日本-TY-1-流量倍率:1.2", "Proxy"],
                1_000,
                10_000,
            ),
        ];

        ledger.record(today, 1_000, &sample);
        let report = ledger.report(today, 1, 3);
        assert_eq!((report.upload, report.download), (2_000, 20_000));
        assert_eq!((report.converted_upload, report.converted_download), (1_400, 14_000));
        let process = &report.processes[0];
        assert_eq!((process.converted_upload, process.converted_download), (1_400, 14_000));
        let day = &report.daily[0];
        assert_eq!((day.converted_upload, day.converted_download), (1_400, 14_000));

        ledger.flush().unwrap();
        drop(ledger);
        let reopened = TrafficLedger::open(&directory).unwrap();
        let report = reopened.report(today, 1, 3);
        assert_eq!((report.converted_upload, report.converted_download), (1_400, 14_000));
    }

    #[test]
    fn defaults_legacy_rows_to_unit_multiplier() {
        let directory = temp_directory("legacy");
        let today = date(2026, 12, 29);
        fs::write(
            directory.join("2026-12-29.json"),
            r#"{"rows":[["chrome.exe","example.com",100,2000]]}"#,
        )
        .unwrap();
        let ledger = TrafficLedger::open(&directory).unwrap();
        let report = ledger.report(today, 1, 3);
        assert_eq!((report.upload, report.download), (100, 2000));
        assert_eq!((report.converted_upload, report.converted_download), (100, 2000));
    }

    #[test]
    fn builds_hourly_series_for_each_scope() {
        use chrono::TimeZone as _;

        let directory = temp_directory("series");
        let mut ledger = TrafficLedger::open(&directory).unwrap();
        let today = date(2026, 12, 29);
        let timestamp = chrono::Local
            .with_ymd_and_hms(2026, 12, 29, 14, 30, 0)
            .unwrap()
            .timestamp();
        ledger.record(
            today,
            timestamp,
            &[
                snapshot("a", "chrome.exe", "a.example.com", &["节点-流量倍率:0.5"], 100, 1_000),
                snapshot("b", "steam.exe", "b.example.com", &["节点-流量倍率:0.5"], 7, 70),
            ],
        );

        let process = ledger.series(
            today,
            1,
            &TrafficSeriesQuery {
                scope: TrafficSeriesScope::Process,
                name: "chrome.exe".to_owned(),
                host: None,
            },
        );
        assert_eq!(process.bucket_hours, 1);
        assert_eq!(process.points.len(), 24);
        let active = &process.points[14];
        assert_eq!((active.upload, active.download), (100, 1_000));
        assert_eq!(process.points.iter().map(|point| point.download).sum::<u64>(), 1_000);

        let host = ledger.series(
            today,
            1,
            &TrafficSeriesQuery {
                scope: TrafficSeriesScope::Host,
                name: "b.example.com".to_owned(),
                host: None,
            },
        );
        assert_eq!(host.points[14].download, 70);

        let pair = ledger.series(
            today,
            7,
            &TrafficSeriesQuery {
                scope: TrafficSeriesScope::Pair,
                name: "chrome.exe".to_owned(),
                host: Some("a.example.com".to_owned()),
            },
        );
        assert_eq!(pair.bucket_hours, 3);
        assert_eq!(pair.points.len(), 56);
        assert_eq!(pair.points.iter().map(|point| point.upload).sum::<u64>(), 100);

        let day = ledger.series(
            today,
            30,
            &TrafficSeriesQuery {
                scope: TrafficSeriesScope::Day,
                name: "2026-12-29".to_owned(),
                host: None,
            },
        );
        assert_eq!(day.bucket_hours, 1);
        assert_eq!(day.points.len(), 24);
        assert_eq!(day.points[14].download, 1_070);

        ledger.flush().unwrap();
        drop(ledger);
        let reopened = TrafficLedger::open(&directory).unwrap();
        let reloaded = reopened.series(
            today,
            1,
            &TrafficSeriesQuery {
                scope: TrafficSeriesScope::Process,
                name: "chrome.exe".to_owned(),
                host: None,
            },
        );
        assert_eq!(reloaded.points[14].download, 1_000);
    }

    #[test]
    fn clamps_report_window() {
        let directory = temp_directory("clamp");
        let ledger = TrafficLedger::open(&directory).unwrap();
        let today = date(2026, 12, 29);
        let report = ledger.report(today, 0, 3);
        assert_eq!(report.days, 1);
        assert_eq!(report.daily.len(), 1);
        let wide = ledger.report(today, 10_000, 3);
        assert_eq!(wide.days, 366);
        assert_eq!(wide.daily.len(), 366);
        assert_eq!(report.sample_interval_seconds, 3);
        assert_eq!(report.sampled_at, 0);
    }
}
