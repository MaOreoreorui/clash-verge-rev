use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectionSnapshot {
    pub id: String,
    pub process: String,
    pub host: String,
    pub destination_ip: String,
    pub upload: u64,
    pub download: u64,
    pub chains: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TrafficTopRow {
    pub name: String,
    pub upload: u64,
    pub download: u64,
    pub converted_upload: u64,
    pub converted_download: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TrafficPairRow {
    pub process: String,
    pub host: String,
    pub upload: u64,
    pub download: u64,
    pub converted_upload: u64,
    pub converted_download: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TrafficDayRow {
    pub date: String,
    pub upload: u64,
    pub download: u64,
    pub converted_upload: u64,
    pub converted_download: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TrafficReport {
    pub days: u32,
    pub start_date: String,
    pub end_date: String,
    pub upload: u64,
    pub download: u64,
    pub converted_upload: u64,
    pub converted_download: u64,
    pub processes: Vec<TrafficTopRow>,
    pub hosts: Vec<TrafficTopRow>,
    pub pairs: Vec<TrafficPairRow>,
    pub daily: Vec<TrafficDayRow>,
    pub sampled_at: i64,
    pub process_names_available: bool,
    pub sample_interval_seconds: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum TrafficSeriesScope {
    Process,
    Host,
    Pair,
    Day,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TrafficSeriesQuery {
    pub scope: TrafficSeriesScope,
    pub name: String,
    pub host: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TrafficSeriesPoint {
    pub start: i64,
    pub end: i64,
    pub upload: u64,
    pub download: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct TrafficSeries {
    pub bucket_hours: u32,
    pub points: Vec<TrafficSeriesPoint>,
}
