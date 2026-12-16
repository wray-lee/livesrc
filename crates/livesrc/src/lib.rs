//! livesrc CLI library surface for Seam B tests: pure render functions + exit codes.
//! Ticket 01 scope only: default single-URL mode, --json, exit codes.
//! shortcut: -F/color/spinner/i18n belong to ticket 02; render here takes plain options.

pub mod render;

use livesrc_core::Extraction;

pub fn exit_code_for(extraction: &Extraction, _has_error: bool) -> i32 {
    if extraction.room.live_status == livesrc_core::LiveStatus::Offline {
        3
    } else {
        0
    }
}
pub fn exit_code_for_parse_error() -> i32 {
    2
}
pub fn exit_code_for_runtime_error() -> i32 {
    1
}
