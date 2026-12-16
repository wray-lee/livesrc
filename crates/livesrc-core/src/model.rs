use crate::error::Error;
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

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Format::Flv => "flv",
            Format::Hls => "hls",
        }
    }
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

/// Numeric resolution alias: "720" matches "720p", "720p60", "720p60-portrait"
/// (case-insensitive p; an optional frame-rate / non-alphanumeric suffix follows).
fn resolution_matches(name: &str, digits: &str) -> bool {
    let Some(rest) = name.strip_prefix(digits) else {
        return false;
    };
    let Some(rest) = rest.strip_prefix('p').or_else(|| rest.strip_prefix('P')) else {
        return false;
    };
    let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
    rest.is_empty()
        || !rest
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric())
}

impl Filter {
    /// Pick a quality from a list. Matching order: best/worst, exact original
    /// name, then numeric resolution ("720" matches 720p and 720p60; highest rank
    /// wins among matches). None if list empty or nothing matches.
    pub fn pick_quality<'a>(&self, qualities: &'a [Quality]) -> Option<&'a Quality> {
        match self.quality.as_deref() {
            None => top_quality(qualities),
            Some(q) if q.eq_ignore_ascii_case("best") => top_quality(qualities),
            Some(q) if q.eq_ignore_ascii_case("worst") => qualities.iter().fold(None, |acc, q| {
                Some(acc.filter(|a: &&Quality| a.rank <= q.rank).unwrap_or(q))
            }),
            Some(name) => {
                if let Some(exact) = qualities.iter().find(|q| q.name == name) {
                    return Some(exact);
                }
                if name.is_empty() || !name.chars().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                let mut best: Option<&Quality> = None;
                for q in qualities {
                    if resolution_matches(&q.name, name) && best.is_none_or(|b| q.rank > b.rank) {
                        best = Some(q);
                    }
                }
                best
            }
        }
    }

    /// Keep the first stream matching all set fields (0 or 1 stream out).
    /// Line/format narrow the set first, then quality is picked among the rest,
    /// so e.g. --format flv still succeeds when the top quality lacks FLV.
    /// With format unset, quality still comes first, then FLV is preferred over
    /// HLS within that quality (CN platforms carry both; Twitch/YouTube only HLS);
    /// the platform's first line wins ties.
    pub fn apply_filter(&self, streams: Vec<Stream>) -> Vec<Stream> {
        let narrowed: Vec<Stream> = streams
            .into_iter()
            .filter(|s| {
                self.line.as_deref().is_none_or(|l| s.line == l)
                    && self.format.is_none_or(|f| s.format == f)
            })
            .collect();
        if narrowed.is_empty() {
            return Vec::new();
        }
        let qualities: Vec<Quality> = narrowed.iter().map(|s| s.quality.clone()).collect();
        let Some(target) = self.pick_quality(&qualities).map(|q| q.name.clone()) else {
            return Vec::new();
        };
        let mut fallback: Option<Stream> = None;
        for s in narrowed {
            if s.quality.name != target {
                continue;
            }
            if self.format.is_some() || s.format == Format::Flv {
                return vec![s];
            }
            if fallback.is_none() {
                fallback = Some(s);
            }
        }
        fallback.into_iter().collect()
    }

    /// Selection::One entry point for platforms: apply the filter and, when it
    /// matches nothing, return a NoMatch error that lists the available values.
    pub fn select(
        &self,
        streams: Vec<Stream>,
        platform: &str,
        room_id: &str,
    ) -> Result<Vec<Stream>, Error> {
        let available = Availability::of(&streams);
        let picked = self.apply_filter(streams);
        if picked.is_empty() {
            return Err(Error::NoMatch(format!(
                "{} {}: no stream matches quality={} line={} format={}; available qualities: [{}]; lines: [{}]; formats: [{}]",
                platform,
                room_id,
                opt(self.quality.as_deref()),
                opt(self.line.as_deref()),
                self.format.map_or("any", Format::name),
                available.qualities.join(", "),
                available.lines.join(", "),
                available.formats.join(", "),
            )));
        }
        Ok(picked)
    }
}

fn top_quality(qualities: &[Quality]) -> Option<&Quality> {
    // first max wins (streams arrive pre-sorted; platform line order preserved)
    qualities.iter().fold(None, |acc: Option<&Quality>, q| {
        Some(acc.filter(|a| a.rank >= q.rank).unwrap_or(q))
    })
}

fn opt(v: Option<&str>) -> &str {
    v.unwrap_or("any")
}

struct Availability {
    qualities: Vec<String>,
    lines: Vec<String>,
    formats: Vec<&'static str>,
}

impl Availability {
    fn of(streams: &[Stream]) -> Self {
        let mut qualities = Vec::new();
        let mut lines = Vec::new();
        let mut formats = Vec::new();
        for s in streams {
            if !qualities.contains(&s.quality.name) {
                qualities.push(s.quality.name.clone());
            }
            if !lines.contains(&s.line) {
                lines.push(s.line.clone());
            }
            let f = s.format.name();
            if !formats.contains(&f) {
                formats.push(f);
            }
        }
        Self {
            qualities,
            lines,
            formats,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Extraction {
    pub schema_version: u32,
    pub room: Room,
    pub streams: Vec<Stream>,
}
