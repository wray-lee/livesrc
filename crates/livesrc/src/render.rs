use livesrc_core::{Extraction, LiveStatus};

#[derive(Debug, PartialEq, Eq)]
pub enum RenderError {
    Offline,
    NoStreams,
}

/// Default mode: exactly one best stream URL (+ newline). Any non-Live (Offline/Rerun) => Offline error (exit 3).
pub fn render_default(extraction: &Extraction) -> Result<String, RenderError> {
    if extraction.room.live_status != LiveStatus::Live {
        return Err(RenderError::Offline);
    }
    let first = extraction.streams.first().ok_or(RenderError::NoStreams)?;
    Ok(format!("{}\n", first.url))
}

/// --json mode: full structured Extraction (schema_version included). Offline still renders.
pub fn render_json(extraction: &Extraction) -> Result<String, String> {
    serde_json::to_string_pretty(extraction).map_err(|e| e.to_string())
}
