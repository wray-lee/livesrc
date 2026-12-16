//! livesrc CLI library surface for Seam B tests: pure render functions + exit codes.

pub mod render;

use livesrc_core::{Extraction, LiveStatus};

pub fn exit_code_for(extraction: &Extraction) -> i32 {
    if extraction.room.live_status != LiveStatus::Live {
        3
    } else {
        0
    }
}
