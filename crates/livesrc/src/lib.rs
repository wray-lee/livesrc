//! livesrc CLI library surface for Seam B tests: pure render functions + exit codes.

pub mod render;

use livesrc_core::{Extraction, Filter, LiveStatus, Selection};

/// Map CLI output mode + filter flags to the core Selection.
/// -F/--json (all = true) ask for every stream; default mode always uses
/// Selection::One so per-quality platforms skip fetching unused qualities.
pub fn build_selection(all: bool, filter: Filter) -> Selection {
    if all {
        Selection::All
    } else {
        Selection::One(filter)
    }
}

pub fn exit_code_for(extraction: &Extraction) -> i32 {
    if extraction.room.live_status != LiveStatus::Live {
        3
    } else {
        0
    }
}
