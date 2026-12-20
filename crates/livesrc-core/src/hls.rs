//! HLS master playlist parsing (pure function, no new dependency per spec).
//! Handles the Twitch v2 shape, plus v1 EXT-X-MEDIA naming as a fallback.
//! shortcut: attributes parsed with a small hand-rolled splitter (quoted values
//! may contain commas); upgrade only if a quoted value ever contains an escaped quote.

use crate::model::{Format, Quality, Stream};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub name: String,
    pub bandwidth: Option<u64>,
    pub resolution: Option<(u32, u32)>,
    pub framerate: Option<f64>,
    pub codec: Option<String>,
    pub portrait: bool,
    pub audio_only: bool,
    pub url: String,
}

fn split_attrs(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    let mut key = String::new();
    let mut val = String::new();
    let mut reading_val = false;
    for ch in s.chars() {
        if ch == '"' {
            in_q = !in_q;
            if reading_val {
                val.push(ch);
            }
            continue;
        }
        if ch == ',' && !in_q {
            if reading_val {
                out.push((key.clone(), val.clone()));
                key.clear();
                val.clear();
                reading_val = false;
            }
            continue;
        }
        if ch == '=' && !in_q && !reading_val {
            reading_val = true;
            continue;
        }
        if reading_val {
            val.push(ch);
        } else {
            key.push(ch);
        }
        let _ = &mut cur;
    }
    if reading_val {
        out.push((key, val));
    }
    out
}

fn unquote(v: &str) -> String {
    v.trim_matches('"').to_string()
}

/// Parse a master playlist into variants. Media groups (v1) provide NAME for VIDEO groups.
pub fn parse_variants(text: &str) -> Vec<Variant> {
    let mut media_names: HashMap<String, String> = HashMap::new();
    let mut pending: Option<HashMap<String, String>> = None;
    let mut variants = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA:") {
            let attrs: HashMap<String, String> = split_attrs(rest).into_iter().collect();
            if let (Some(g), Some(n)) = (attrs.get("GROUP-ID"), attrs.get("NAME")) {
                media_names.insert(unquote(g), unquote(n));
            }
        } else if let Some(rest) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            pending = Some(split_attrs(rest).into_iter().collect());
        } else if line.starts_with('#') {
            continue;
        } else if !line.is_empty() {
            if let Some(attrs) = pending.take() {
                let get = |k: &str| attrs.get(k).map(|v| unquote(v));
                let stable = get("STABLE-VARIANT-ID");
                let ivs_name = get("IVS-NAME");
                let video_group = get("VIDEO");
                let mut name = stable
                    .clone()
                    .or_else(|| ivs_name.clone())
                    .or_else(|| {
                        video_group
                            .as_ref()
                            .and_then(|g| media_names.get(g).cloned())
                    })
                    .unwrap_or_default();
                if name.is_empty() {
                    if let Some(res) = get("RESOLUTION") {
                        name = format!("{}p", res.split('x').nth(1).unwrap_or(""));
                    }
                }
                let groups = get("IVS-GROUPS").unwrap_or_default();
                let portrait = groups.split(',').any(|g| g.trim() == "portrait");
                let audio_only = name == "audio_only"
                    || video_group.as_deref() == Some("audio_only")
                    || get("CODECS")
                        .map(|c| {
                            !c.contains("avc1")
                                && !c.contains("hev1")
                                && !c.contains("hvc1")
                                && !c.contains("av01")
                        })
                        .unwrap_or(false)
                        && stable.as_deref() == Some("audio_only");
                variants.push(Variant {
                    name,
                    bandwidth: get("BANDWIDTH").and_then(|v| v.parse().ok()),
                    resolution: get("RESOLUTION").and_then(|r| {
                        let mut p = r.split('x');
                        Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
                    }),
                    framerate: get("FRAME-RATE").and_then(|v| v.parse().ok()),
                    codec: get("CODECS"),
                    portrait,
                    audio_only: audio_only || stable.as_deref() == Some("audio_only"),
                    url: line.to_string(),
                });
            }
        }
    }
    variants
}

/// Quality rank: height*1000 + fps (so 1080p60 > 1080p30 > 720p60). audio_only = -1 (last).
pub fn quality_rank(v: &Variant) -> i64 {
    if v.audio_only {
        return -1;
    }
    let h: i64 = match v.resolution {
        Some((w, h)) => {
            if h > w {
                w as i64
            } else {
                h as i64
            }
        }
        None => parse_height(&v.name).unwrap_or(0),
    };
    let fps: i64 = v.framerate.map(|f| f.round() as i64).unwrap_or(0);
    h * 1000 + fps
}

fn parse_height(name: &str) -> Option<i64> {
    let digits: String = name.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn codec_label(v: &Variant) -> Option<String> {
    let codecs = v.codec.as_deref()?;
    if codecs.contains("av01") {
        Some("av1".into())
    } else if codecs.contains("hev1") || codecs.contains("hvc1") {
        Some("hevc".into())
    } else if codecs.contains("avc1") {
        Some("h264".into())
    } else {
        None
    }
}

/// Convert variants to sorted Streams: rank desc, audio_only last. Line = host of variant URL.
pub fn variants_to_streams(variants: &[Variant]) -> Vec<Stream> {
    let mut streams: Vec<Stream> = variants
        .iter()
        .map(|v| {
            let line = host_of(&v.url);
            Stream {
                quality: Quality {
                    name: v.name.clone(),
                    rank: quality_rank(v),
                    bitrate_bps: v.bandwidth,
                    codec: codec_label(v),
                },
                line,
                format: Format::Hls,
                url: v.url.clone(),
                headers: HashMap::new(),
            }
        })
        .collect();
    streams.sort_by_key(|a| std::cmp::Reverse(a.quality.rank));
    streams
}

fn host_of(url: &str) -> String {
    url.split("://")
        .nth(1)
        .and_then(|r| r.split('/').next())
        .unwrap_or("")
        .to_string()
}

/// Convenience for the Twitch path: parse + convert in one call.
pub fn parse_master(text: &str) -> Vec<Stream> {
    let variants = parse_variants(text);
    variants_to_streams(&variants)
}

#[cfg(test)]
mod unit_tests {
    use super::*;
    const FIXTURE: &str = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=8000000,RESOLUTION=1920x1080,CODECS=\"avc1.4D402A,mp4a.40.2\",FRAME-RATE=60.000,STABLE-VARIANT-ID=\"1080p60\",IVS-GROUPS=\"landscape\"\nhttps://apn1.playlist.ttvnw.net/v1/playlist/AAA\n#EXT-X-STREAM-INF:BANDWIDTH=3000000,RESOLUTION=1280x720,CODECS=\"avc1.4D401F,mp4a.40.2\",FRAME-RATE=60.000,STABLE-VARIANT-ID=\"720p60\",IVS-GROUPS=\"landscape\"\nhttps://apn1.playlist.ttvnw.net/v1/playlist/BBB\n#EXT-X-STREAM-INF:BANDWIDTH=200000,CODECS=\"mp4a.40.2\",STABLE-VARIANT-ID=\"audio_only\",IVS-GROUPS=\"landscape,portrait\"\nhttps://apn1.playlist.ttvnw.net/v1/playlist/CCC\n#EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1080x1920,CODECS=\"hev1.1.6\",STABLE-VARIANT-ID=\"1080p60-portrait\",IVS-NAME=\"1080p60\",IVS-GROUPS=\"portrait\"\nhttps://apn2.playlist.ttvnw.net/v1/playlist/DDD\n";
    #[test]
    fn parses_resolution_bitrate_name_and_audio_only() {
        let v = parse_variants(FIXTURE);
        assert_eq!(v.len(), 4);
        let s = v.iter().find(|x| x.name == "1080p60").unwrap();
        assert_eq!(s.resolution, Some((1920, 1080)));
        assert_eq!(s.bandwidth, Some(8000000));
        assert!(!s.audio_only && !s.portrait);
        let a = v.iter().find(|x| x.name == "audio_only").unwrap();
        assert!(a.audio_only);
        let p = v.iter().find(|x| x.name == "1080p60-portrait").unwrap();
        assert!(p.portrait);
        assert_eq!(p.resolution, Some((1080, 1920)));
    }
    #[test]
    fn streams_sorted_audio_last_with_line_and_format() {
        let streams = parse_master(FIXTURE);
        assert_eq!(streams.len(), 4);
        assert_eq!(streams.last().unwrap().quality.name, "audio_only");
        assert_eq!(streams[0].quality.name, "1080p60");
        assert_eq!(streams[0].line, "apn1.playlist.ttvnw.net");
        assert_eq!(streams[0].format, Format::Hls);
        assert_eq!(streams[0].quality.bitrate_bps, Some(8000000));
        assert_eq!(streams[0].quality.codec.as_deref(), Some("h264"));
    }
}
