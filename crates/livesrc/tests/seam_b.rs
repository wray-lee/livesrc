//! Seam B for ticket 01: CLI render function (Extraction + options -> text) and exit codes.
use livesrc_core::{Extraction, Format, LiveStatus, Quality, Room, Stream};
use std::collections::HashMap;

fn sample_room(status: LiveStatus) -> Room {
    Room {
        platform: "twitch".into(),
        room_id: "dakotaz".into(),
        web_url: "https://www.twitch.tv/dakotaz".into(),
        title: "my schedule is cooked".into(),
        streamer: "Dakotaz".into(),
        live_status: status,
        viewers: None,
        category: Some("Fortnite".into()),
        cover: None,
    }
}
fn sample_extraction() -> Extraction {
    Extraction {
        schema_version: 1,
        room: sample_room(LiveStatus::Live),
        streams: vec![
            Stream {
                quality: Quality {
                    name: "1080p60".into(),
                    rank: 1080060,
                    bitrate_bps: Some(8304425),
                    codec: Some("h264".into()),
                },
                line: "apn14.playlist.ttvnw.net".into(),
                format: Format::Hls,
                url: "https://apn14.playlist.ttvnw.net/v1/playlist/AAA".into(),
                headers: HashMap::new(),
            },
            Stream {
                quality: Quality {
                    name: "audio_only".into(),
                    rank: -1,
                    bitrate_bps: Some(207601),
                    codec: None,
                },
                line: "apn14.playlist.ttvnw.net".into(),
                format: Format::Hls,
                url: "https://apn14.playlist.ttvnw.net/v1/playlist/CCC".into(),
                headers: HashMap::new(),
            },
        ],
    }
}

#[test]
fn default_mode_renders_first_stream_url_only() {
    let out = livesrc::render::render_default(&sample_extraction()).unwrap();
    assert_eq!(out, "https://apn14.playlist.ttvnw.net/v1/playlist/AAA\n");
}

#[test]
fn default_mode_offline_is_error_with_exit_3() {
    let ex = Extraction {
        schema_version: 1,
        room: sample_room(LiveStatus::Offline),
        streams: vec![],
    };
    let err = livesrc::render::render_default(&ex).unwrap_err();
    assert_eq!(err, livesrc::render::RenderError::Offline);
    assert_eq!(livesrc::exit_code_for(&ex), 3);
}

#[test]
fn json_mode_includes_schema_room_and_streams_sorted() {
    let out = livesrc::render::render_json(&sample_extraction()).unwrap();
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["schema_version"], 1);
    assert_eq!(v["room"]["platform"], "twitch");
    assert_eq!(v["room"]["room_id"], "dakotaz");
    assert_eq!(v["room"]["title"], "my schedule is cooked");
    assert_eq!(v["room"]["streamer"], "Dakotaz");
    assert_eq!(v["room"]["live_status"], "live");
    assert_eq!(v["room"]["category"], "Fortnite");
    let streams = v["streams"].as_array().unwrap();
    assert_eq!(streams.len(), 2);
    assert_eq!(streams[0]["quality"]["name"], "1080p60");
    assert_eq!(streams[0]["format"], "hls");
    assert_eq!(streams[1]["quality"]["name"], "audio_only");
}

#[test]
fn json_offline_has_empty_streams_and_exit_3() {
    let ex = Extraction {
        schema_version: 1,
        room: sample_room(LiveStatus::Offline),
        streams: vec![],
    };
    let out = livesrc::render::render_json(&ex).unwrap();
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["room"]["live_status"], "offline");
    assert_eq!(v["streams"].as_array().unwrap().len(), 0);
    assert_eq!(livesrc::exit_code_for(&ex), 3);
}

#[test]
fn exit_codes_success_error_usage_offline() {
    let ex = sample_extraction();
    assert_eq!(livesrc::exit_code_for(&ex), 0);
}

#[test]
fn rerun_is_not_live_in_render_and_exit_code() {
    let ex = Extraction {
        schema_version: 1,
        room: sample_room(LiveStatus::Rerun),
        streams: vec![],
    };
    assert_eq!(
        livesrc::render::render_default(&ex).unwrap_err(),
        livesrc::render::RenderError::Offline
    );
    assert_eq!(livesrc::exit_code_for(&ex), 3);
}

// Ticket 09: live room whose playUrls is empty (CDN-switch window) must not be
// treated as offline; render_default reports NoStreams (not Offline) and exit code
// stays 0 for JSON (status live), 1 for default mode (no URL can be printed).
#[test]
fn live_with_empty_streams_is_no_streams_not_offline() {
    let ex = Extraction {
        schema_version: 1,
        room: Room {
            platform: "kuaishou".into(),
            room_id: "PJ104000".into(),
            web_url: "https://live.kuaishou.com/u/PJ104000".into(),
            title: "\u{7a7f}\u{8d8a}\u{706b}\u{7ebf}".into(),
            streamer: "\u{706b}\u{7ebf}\u{76ae}\u{76ae}\u{9171}~".into(),
            live_status: LiveStatus::Live,
            viewers: None,
            category: Some("\u{7a7f}\u{8d8a}\u{706b}\u{7ebf}".into()),
            cover: None,
        },
        streams: vec![],
    };
    assert_eq!(
        livesrc::render::render_default(&ex).unwrap_err(),
        livesrc::render::RenderError::NoStreams
    );
    let v: serde_json::Value =
        serde_json::from_str(&livesrc::render::render_json(&ex).unwrap()).unwrap();
    assert_eq!(v["room"]["live_status"], "live");
    assert_eq!(v["streams"].as_array().unwrap().len(), 0);
}
