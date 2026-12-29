use super::{CmdResult, CommandFailure};
use crate::core::traffic_stats::TrafficStats;
use crate::process::AsyncHandler;
use clash_verge_traffic_stats::TrafficReport;

#[tauri::command]
#[specta::specta]
pub async fn get_traffic_stats(days: u32) -> CmdResult<Option<TrafficReport>> {
    AsyncHandler::spawn_blocking(move || TrafficStats::global().report(days))
        .await
        .map_err(CommandFailure::plain)
}
