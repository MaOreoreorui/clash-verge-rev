use super::{CmdResult, CommandFailure};
use crate::core::traffic_stats::TrafficStats;
use crate::process::AsyncHandler;
use clash_verge_traffic_stats::{TrafficReport, TrafficSeries, TrafficSeriesQuery};

#[tauri::command]
#[specta::specta]
pub async fn get_traffic_stats(days: u32) -> CmdResult<Option<TrafficReport>> {
    AsyncHandler::spawn_blocking(move || TrafficStats::global().report(days))
        .await
        .map_err(CommandFailure::plain)
}

#[tauri::command]
#[specta::specta]
pub async fn get_traffic_series(days: u32, query: TrafficSeriesQuery) -> CmdResult<Option<TrafficSeries>> {
    AsyncHandler::spawn_blocking(move || TrafficStats::global().series(days, &query))
        .await
        .map_err(CommandFailure::plain)
}
