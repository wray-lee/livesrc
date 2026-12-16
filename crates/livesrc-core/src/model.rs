use serde::Serialize;
use std::collections::HashMap;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LiveStatus {
    Live,
    Offline,
    Rerun,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Flv,
    Hls,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Quality {
    pub name: String,
    pub rank: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bitrate_bps: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codec: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Room {
    pub platform: String,
    pub room_id: String,
    pub web_url: String,
    pub title: String,
    pub streamer: String,
    pub live_status: LiveStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub viewers: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Stream {
    pub quality: Quality,
    pub line: String,
    pub format: Format,
    pub url: String,
    pub headers: HashMap<String, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Selection {
    All,
    One(Filter),
}

/// Stream filter for Selection::One. None fields match anything.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Filter {
    pub quality: Option<String>,
    pub line: Option<String>,
    pub format: Option<Format>,
}

impl Filter {
    /// Pick a quality from a list. Minimal rule: None/"best" -> highest rank,
    /// "worst" -> lowest rank, else exact name match. None if list empty or name absent.
    pub fn pick_quality<'a>(&self, qualities: &'a [Quality]) -> Option<&'a Quality> {
        match self.quality.as_deref() {
            // first max/min wins (streams arrive pre-sorted; matches old truncate(1))
            None | Some("best") => qualities.iter().fold(None, |acc, q| {
                Some(acc.filter(|a| a.rank >= q.rank).unwrap_or(q))
            }),
            Some("worst") => qualities.iter().fold(None, |acc, q| {
                Some(acc.filter(|a| a.rank <= q.rank).unwrap_or(q))
            }),
            Some(name) => qualities.iter().find(|q| q.name == name),
        }
    }

    /// Keep the first stream matching all set fields (0 or 1 stream out).
    /// Line/format narrow the set first, then quality is picked among the rest,
    /// so e.g. --format flv still succeeds when the top quality lacks FLV.
    pub fn apply_filter(&self, streams: Vec<Stream>) -> Vec<Stream> {
        let streams: Vec<Stream> = streams
            .into_iter()
            .filter(|s| {
                self.line.as_deref().is_none_or(|l| s.line == l)
                    && self.format.is_none_or(|f| s.format == f)
            })
            .collect();
        if streams.is_empty() {
            return Vec::new();
        }
        let qualities: Vec<Quality> = streams.iter().map(|s| s.quality.clone()).collect();
        let target = self.pick_quality(&qualities).map(|q| q.name.clone());
        // filter quality set but absent from the narrowed set -> no match
        if self.quality.is_some() && target.is_none() {
            return Vec::new();
        }
        streams
            .into_iter()
            .find(|s| target.as_deref().is_none_or(|n| s.quality.name == n))
            .into_iter()
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Extraction {
    pub schema_version: u32,
    pub room: Room,
    pub streams: Vec<Stream>,
}
