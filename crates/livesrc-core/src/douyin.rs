//! Douyin platform: signed web/enter + unsigned reflow fallback.
//! a_bogus is a faithful Rust port of streamget ab_sign.py (MIT);
//! see .scratch/research/douyin.md. KATs at the bottom of this file.

use crate::error::Error;
use crate::model::{
    Extraction, Format, LiveStatus, Quality, Room, Selection, Stream, SCHEMA_VERSION,
};
use crate::platform::Platform;
use crate::session::Session;
use crate::transport::Request;
use async_trait::async_trait;
use std::collections::{HashMap, HashSet};

pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";
// biliup DEFAULT_TTWID; fallback when union/register fails.
pub const DEFAULT_TTWID: &str = "1%7Cu7ogdHsSmHtxbt4hjDCNvcLfVJz78CTM0TTWU8Hio8w%7C1751545220%7C18aac967e501e9d6c13384335ced3523c46a0b1cc4535c7213bc2506a7f462c8";
const ENTER_URL: &str = "https://live.douyin.com/webcast/room/web/enter/";
const REFLOW_URL: &str = "https://webcast.amemv.com/webcast/room/reflow/info/";
const UNION_REGISTER_URL: &str = "https://ttwid.bytedance.com/ttwid/union/register/";
const WINDOW_ENV: &str = "1920|1080|1920|1040|0|30|0|0|1872|92|1920|1040|1857|92|1|24|Win32";
const PAGE_ID: u64 = 110624;
const AID: u64 = 6383;
const LIVE_ENDED_PROMPT: &str = "直播已结束";

pub struct Douyin;

impl Douyin {
    pub fn host_match(url: &str) -> Option<String> {
        let u = url.trim();
        let after = u.split_once("://").map(|x| x.1).unwrap_or(u);
        let host_path = after.split(['?', '#']).next()?;
        let mut parts = host_path.split('/');
        let host = parts.next()?.to_ascii_lowercase();
        let is_douyin = host == "douyin.com" || host.ends_with(".douyin.com");
        let is_amemv = host == "amemv.com" || host.ends_with(".amemv.com");
        if !is_douyin && !is_amemv {
            return None;
        }
        let joined = parts.collect::<Vec<_>>().join("/");
        let first = joined.split('/').next().unwrap_or("");
        if first.is_empty() {
            return None;
        }
        // v.douyin.com carries an opaque short code, not a web_rid. Return the
        // empty marker like kuaishou: lib.rs passes the full URL through and
        // extract() follows the redirect to the reflow/share target.
        if host == "v.douyin.com" {
            return Some(String::new());
        }
        // Reflow page and iesdouyin share targets carry room_id/sec_uid in
        // path+query; the path token alone loses the query, so pass the
        // full URL through and let extract() parse reflow_keys from it.
        if joined.contains("/reflow/") || joined.starts_with("share/user/") {
            return Some(String::new());
        }
        Some(joined.trim_end_matches('/').to_string())
    }
}

// Query param value from a URL (first match), empty when absent.
fn query_param(url: &str, key: &str) -> String {
    let Some(q) = url.split('?').nth(1) else {
        return String::new();
    };
    let q = q.split('#').next().unwrap_or(q);
    for pair in q.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        if k == key {
            return v.to_string();
        }
    }
    String::new()
}

// Reflow page URL (webcast.amemv.com/douyin/webcast/reflow/<room_id>) and the
// iesdouyin share-user target both carry room_id/sec_uid in path or query.
fn reflow_keys(url: &str) -> Option<(String, String)> {
    let lower = url.to_ascii_lowercase();
    if let Some(i) = lower.find("/reflow/") {
        let rid = url[i + "/reflow/".len()..]
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("")
            .trim();
        if !rid.is_empty() {
            return Some((rid.to_string(), query_param(url, "sec_user_id")));
        }
    }
    let sec = query_param(url, "sec_user_id");
    if !sec.is_empty() {
        return Some((String::new(), sec));
    }
    if let Some(i) = url.find("/share/user/") {
        let sec = url[i + "/share/user/".len()..]
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("");
        if !sec.is_empty() {
            return Some((String::new(), sec.to_string()));
        }
    }
    None
}

fn normalise(token: &str) -> Option<(&'static str, String)> {
    let t = token.trim().trim_start_matches('/');
    if t.is_empty() {
        return None;
    }
    if let Some(rest) = t.strip_prefix("user/") {
        let sec = rest.split('/').next().unwrap_or("").trim();
        return Some(("sec_uid", sec.to_string()));
    }
    if let Some(rest) = t.strip_prefix("live/") {
        let id = rest
            .split('/')
            .next()
            .unwrap_or("")
            .trim()
            .trim_start_matches('+');
        if !id.is_empty() {
            return Some(("web_rid", id.to_string()));
        }
        return None;
    }
    let first = t
        .split('/')
        .next()
        .unwrap_or("")
        .trim()
        .trim_start_matches('+');
    if first.is_empty() {
        return None;
    }
    if first.len() == 19 && first.chars().all(|c| c.is_ascii_digit()) {
        return Some(("room_id", first.to_string()));
    }
    if first.chars().all(|c| c.is_ascii_digit()) {
        return Some(("web_rid", first.to_string()));
    }
    Some(("unique", first.to_string()))
}
fn hex_from_rng(rng: &dyn crate::session::Rng, len: usize) -> String {
    const HEX: &[u8] = b"abcdef0123456789";
    (0..len)
        .map(|_| HEX[(rng.next_u64() % 16) as usize] as char)
        .collect()
}

fn ms_token(rng: &dyn crate::session::Rng, len: usize) -> String {
    const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_-";
    (0..len)
        .map(|_| CHARSET[(rng.next_u64() % 64) as usize] as char)
        .collect()
}

fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn form_encode(params: &[(String, String)]) -> String {
    params
        .iter()
        .map(|(k, v)| format!("{}={}", urlencode(k), urlencode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn snippet(s: &str) -> String {
    s.chars().take(200).collect()
}

fn first_url(list: Option<&serde_json::Value>) -> Option<String> {
    list?
        .as_array()?
        .iter()
        .filter_map(|v| v.as_str())
        .find(|s| !s.is_empty())
        .map(|s| s.to_string())
}

fn host_of(url: &str) -> String {
    url.split("://")
        .nth(1)
        .and_then(|r| r.split('/').next())
        .unwrap_or("")
        .to_string()
}

fn https_url(u: &str) -> String {
    u.strip_prefix("http://")
        .map(|r| format!("https://{}", r))
        .unwrap_or_else(|| u.to_string())
}
// SM3 (GB/T 32905-2016), faithful to streamget ab_sign.py SM3 class.

fn rotl(x: u32, n: u32) -> u32 {
    let n = n % 32;
    if n == 0 {
        x
    } else {
        x.rotate_left(n)
    }
}

fn ff(j: usize, x: u32, y: u32, z: u32) -> u32 {
    if j < 16 {
        x ^ y ^ z
    } else {
        (x & y) | (x & z) | (y & z)
    }
}

fn gg(j: usize, x: u32, y: u32, z: u32) -> u32 {
    if j < 16 {
        x ^ y ^ z
    } else {
        (x & y) | (!x & z)
    }
}

fn tj(j: usize) -> u32 {
    if j < 16 {
        0x79cc_4519
    } else {
        0x7a87_9d8a
    }
}

fn sm3(data: &[u8]) -> [u8; 32] {
    let mut reg: [u32; 8] = [
        1937774191, 1226093241, 388252375, 3666478592, 2842636476, 372324522, 3817729613,
        2969243214,
    ];
    let bitlen = (data.len() as u64) * 8;
    let mut chunk = data.to_vec();
    chunk.push(0x80);
    while chunk.len() % 64 != 56 {
        chunk.push(0);
    }
    chunk.extend_from_slice(&bitlen.to_be_bytes());
    for block in chunk.as_chunks::<64>().0 {
        let mut w = [0u32; 132];
        for t in 0..16 {
            w[t] = u32::from_be_bytes([
                block[4 * t],
                block[4 * t + 1],
                block[4 * t + 2],
                block[4 * t + 3],
            ]);
        }
        for j in 16..68 {
            let x = w[j - 16] ^ w[j - 9] ^ rotl(w[j - 3], 15);
            w[j] = x ^ rotl(x, 15) ^ rotl(x, 23) ^ rotl(w[j - 13], 7) ^ w[j - 6];
        }
        for j in 0..64 {
            w[j + 68] = w[j] ^ w[j + 4];
        }
        let (mut a, mut b, mut c, mut d) = (reg[0], reg[1], reg[2], reg[3]);
        let (mut e, mut f, mut g, mut h) = (reg[4], reg[5], reg[6], reg[7]);
        for j in 0..64 {
            let ss1 = rotl(
                rotl(a, 12)
                    .wrapping_add(e)
                    .wrapping_add(rotl(tj(j), j as u32)),
                7,
            );
            let ss2 = ss1 ^ rotl(a, 12);
            let tt1 = ff(j, a, b, c)
                .wrapping_add(d)
                .wrapping_add(ss2)
                .wrapping_add(w[j + 68]);
            let tt2 = gg(j, e, f, g)
                .wrapping_add(h)
                .wrapping_add(ss1)
                .wrapping_add(w[j]);
            d = c;
            c = rotl(b, 9);
            b = a;
            a = tt1;
            h = g;
            g = rotl(f, 19);
            f = e;
            e = tt2 ^ rotl(tt2, 9) ^ rotl(tt2, 17);
        }
        reg[0] ^= a;
        reg[1] ^= b;
        reg[2] ^= c;
        reg[3] ^= d;
        reg[4] ^= e;
        reg[5] ^= f;
        reg[6] ^= g;
        reg[7] ^= h;
    }
    let mut out = [0u8; 32];
    for (i, word) in reg.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn sm3_double(input: &[u8]) -> [u8; 32] {
    let once = sm3(input);
    sm3(&once)
}
const ALPHABET_S3: &[u8] = b"ckdp1h4ZKsUB80/Mfvw36XIgR25+WQAlEi7NLboqYTOPuzmFjJnryx9HVGDaStCe";
const ALPHABET_S4: &[u8] = b"Dkdpgh2ZmsQB80/MfvV36XI1R45-WUAlEixNLwoqYTOPuzKFjJnry79HbGcaStCe";

fn rc4(key: &[u8], plaintext: &[u8]) -> Vec<u8> {
    let mut state: [u8; 256] = core::array::from_fn(|i| i as u8);
    let mut j: u8 = 0;
    for i in 0..256 {
        j = j.wrapping_add(state[i]).wrapping_add(key[i % key.len()]);
        state.swap(i, j as usize);
    }
    let mut i: u8 = 0;
    let mut j: u8 = 0;
    let mut out = Vec::with_capacity(plaintext.len());
    for &b in plaintext {
        i = i.wrapping_add(1);
        j = j.wrapping_add(state[i as usize]);
        state.swap(i as usize, j as usize);
        let k = state[(state[i as usize].wrapping_add(state[j as usize])) as usize];
        out.push(b ^ k);
    }
    out
}

// result_encrypt from streamget ab_sign: custom base64, ceil(len/3)*4 chars.
fn result_encrypt(input: &[u8], alphabet: &[u8]) -> String {
    let total = (input.len() * 4).div_ceil(3);
    let mut out = String::with_capacity(total);
    let masks = [16515072u32, 258048, 4032, 63];
    let shifts = [18u32, 12, 6, 0];
    for i in 0..total {
        let base = (i / 4) * 3;
        let c1 = input.get(base).copied().unwrap_or(0) as u32;
        let c2 = input.get(base + 1).copied().unwrap_or(0) as u32;
        let c3 = input.get(base + 2).copied().unwrap_or(0) as u32;
        let combined = (c1 << 16) | (c2 << 8) | c3;
        let idx = ((combined & masks[i % 4]) >> shifts[i % 4]) as usize;
        out.push(alphabet[idx] as char);
    }
    out
}

fn gener_random(random_num: u64, option: [u8; 2]) -> [u8; 4] {
    let byte1 = (random_num & 255) as u8;
    let byte2 = ((random_num >> 8) & 255) as u8;
    [
        (byte1 & 170) | (option[0] & 85),
        (byte1 & 85) | (option[0] & 170),
        (byte2 & 170) | (option[1] & 85),
        (byte2 & 85) | (option[1] & 170),
    ]
}

#[cfg(test)]
fn fixed_random_prefix() -> Vec<u8> {
    let mut v = Vec::with_capacity(12);
    v.extend_from_slice(&gener_random(1234, [3, 45]));
    v.extend_from_slice(&gener_random(9876, [1, 0]));
    v.extend_from_slice(&gener_random(5555, [1, 5]));
    v
}

fn random_prefix_from_rng(rng: &dyn crate::session::Rng) -> Vec<u8> {
    let mut v = Vec::with_capacity(12);
    let r0 = rng.next_u64() % 12345;
    let r1 = rng.next_u64() % 12345;
    let r2 = rng.next_u64() % 12345;
    v.extend_from_slice(&gener_random(r0, [3, 45]));
    v.extend_from_slice(&gener_random(r1, [1, 0]));
    v.extend_from_slice(&gener_random(r2, [1, 5]));
    v
}

fn split4(num: u64) -> [u64; 4] {
    [
        (num >> 24) & 255,
        (num >> 16) & 255,
        (num >> 8) & 255,
        num & 255,
    ]
}
// a_bogus: port of streamget ab_sign(query, ua) with injectable clock/prefix.
// Reference: generate_rc4_bb_str(query, ua, window_env) + result_encrypt(s4) + "=".
// end_time = start + 100; pageId 110624; body hashes are the cus double-hash.
pub fn a_bogus(query: &str, ua: &str, now_millis: u64, random_prefix: &[u8]) -> String {
    let start = now_millis;
    let end = start + 100;
    let mut q_in = query.as_bytes().to_vec();
    q_in.extend_from_slice(b"cus");
    let params_list = sm3_double(&q_in);
    let cus_hash = sm3_double(b"cus");
    let ua_rc4 = rc4(&[0u8, 1, 14], ua.as_bytes());
    let ua_b64 = result_encrypt(&ua_rc4, ALPHABET_S3);
    let ua_hash = sm3(ua_b64.as_bytes());
    let mut b: HashMap<u32, u64> = HashMap::new();
    b.insert(8, 3);
    b.insert(18, 44);
    let sb = split4(start);
    b.insert(20, sb[0]);
    b.insert(21, sb[1]);
    b.insert(22, sb[2]);
    b.insert(23, sb[3]);
    b.insert(24, (start / 4294967296) & 255);
    b.insert(25, (start / 1099511627776) & 255);
    let args = [0u64, 1, 14];
    let a0 = split4(args[0]);
    b.insert(26, a0[0]);
    b.insert(27, a0[1]);
    b.insert(28, a0[2]);
    b.insert(29, a0[3]);
    b.insert(30, args[1] / 256);
    b.insert(31, args[1] % 256);
    let a1 = split4(args[1]);
    b.insert(32, a1[0]);
    b.insert(33, a1[1]);
    let a2 = split4(args[2]);
    b.insert(34, a2[0]);
    b.insert(35, a2[1]);
    b.insert(36, a2[2]);
    b.insert(37, a2[3]);
    b.insert(38, params_list[21] as u64);
    b.insert(39, params_list[22] as u64);
    b.insert(40, cus_hash[21] as u64);
    b.insert(41, cus_hash[22] as u64);
    b.insert(42, ua_hash[23] as u64);
    b.insert(43, ua_hash[24] as u64);
    let eb = split4(end);
    b.insert(44, eb[0]);
    b.insert(45, eb[1]);
    b.insert(46, eb[2]);
    b.insert(47, eb[3]);
    b.insert(48, 3);
    b.insert(49, (end / 4294967296) & 255);
    b.insert(50, (end / 1099511627776) & 255);
    let pb = split4(PAGE_ID);
    b.insert(51, PAGE_ID);
    b.insert(52, pb[0]);
    b.insert(53, pb[1]);
    b.insert(54, pb[2]);
    b.insert(55, pb[3]);
    b.insert(56, AID);
    b.insert(57, AID & 255);
    b.insert(58, (AID >> 8) & 255);
    b.insert(59, (AID >> 16) & 255);
    b.insert(60, (AID >> 24) & 255);
    let env_len = WINDOW_ENV.len() as u64;
    b.insert(64, env_len);
    b.insert(65, env_len & 255);
    b.insert(66, (env_len >> 8) & 255);
    b.insert(69, 0);
    b.insert(70, 0);
    b.insert(71, 0);
    let checksum_keys = [
        18u32, 20, 26, 30, 38, 40, 42, 21, 27, 31, 35, 39, 41, 43, 22, 28, 32, 36, 23, 29, 33, 37,
        44, 45, 46, 47, 48, 49, 50, 24, 25, 52, 53, 54, 55, 57, 58, 59, 60, 65, 66, 70, 71,
    ];
    let checksum = checksum_keys
        .iter()
        .fold(0u8, |acc, k| acc ^ (*b.get(k).unwrap_or(&0) as u8));
    let order = [
        18u32, 20, 52, 26, 30, 34, 58, 38, 40, 53, 42, 21, 27, 54, 55, 31, 35, 57, 39, 41, 43, 22,
        28, 32, 60, 36, 23, 29, 33, 37, 44, 45, 59, 46, 47, 48, 49, 50, 24, 25, 65, 66, 70, 71,
    ];
    let mut bb: Vec<u8> = order
        .iter()
        .map(|k| *b.get(k).unwrap_or(&0) as u8)
        .collect();
    bb.extend_from_slice(WINDOW_ENV.as_bytes());
    bb.push(checksum);
    let rc4_bb = rc4(&[121u8], &bb);
    let mut full = random_prefix.to_vec();
    full.extend_from_slice(&rc4_bb);
    format!("{}=", result_encrypt(&full, ALPHABET_S4))
}
fn quality_rank(key: &str) -> i64 {
    match key.to_ascii_lowercase().as_str() {
        "origin" | "full_hd1" => 600,
        "uhd" => 500,
        "hd1" => 400,
        "hd" => 300,
        "sd1" | "sd2" | "sd" => 200,
        "ld" => 100,
        "md" => 50,
        "ao" => -1,
        _ => 0,
    }
}

fn quality_name(key: &str, named: Option<&str>) -> String {
    if let Some(n) = named {
        if !n.is_empty() {
            return n.to_string();
        }
    }
    match key.to_ascii_lowercase().as_str() {
        "origin" | "full_hd1" => "蓝光".to_string(),
        "uhd" => "UHD".to_string(),
        "hd1" | "hd" => "超清".to_string(),
        "sd1" | "sd2" | "sd" => "高清".to_string(),
        "ld" => "标清".to_string(),
        "md" => "流畅".to_string(),
        "ao" => "纯音频".to_string(),
        _ => key.to_string(),
    }
}

// Fake-tier key: unique_id segment from _flv_ onward, else full unique_id or URL path.
fn unique_segment(url: &str) -> String {
    if let Some(q) = url.split('?').nth(1) {
        for pair in q.split('&') {
            if let Some(v) = pair.strip_prefix("unique_id=") {
                if let Some(i) = v.find("_flv_") {
                    return v[i..].to_string();
                }
                return v.to_string();
            }
        }
    }
    url.split('?').next().unwrap_or(url).to_string()
}

fn strip_query_param(url: &str, key: &str, value: &str) -> String {
    let Some((base, rest)) = url.split_once('?') else {
        return url.to_string();
    };
    let (query, frag) = match rest.split_once('#') {
        Some((q, f)) => (q, Some(f)),
        None => (rest, None),
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|p| !p.is_empty())
        .filter(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            !(k == key && v == value)
        })
        .collect();
    let mut out = base.to_string();
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(f) = frag {
        out.push('#');
        out.push_str(f);
    }
    out
}

fn strip_only_audio(u: &str) -> String {
    strip_query_param(u, "only_audio", "1")
}

fn strip_reflow_tag(u: &str) -> String {
    strip_query_param(u, "rtm_expr_tag", "reflow_room_info")
}

struct RoomInfo {
    room: Room,
    sec_uid: Option<String>,
    web_rid_out: Option<String>,
    streams: Vec<Stream>,
    wall: bool,
}
#[derive(Clone)]
struct QEntry {
    key: String,
    name: String,
    rank: i64,
    bitrate: Option<u64>,
    codec: Option<String>,
    flv: Option<String>,
    hls: Option<String>,
}

fn normalise_codec(s: &str) -> Option<String> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let l = t.to_ascii_lowercase();
    if l == "265" || l == "hevc" || l == "h265" || l == "h.265" {
        Some("hevc".into())
    } else if l == "264" || l == "h264" || l == "h.264" {
        Some("h264".into())
    } else if l == "av1" {
        Some("av1".into())
    } else {
        Some(t.to_string())
    }
}

fn collect_streams(
    room_value: &serde_json::Value,
    headers: &HashMap<String, String>,
) -> Vec<Stream> {
    let su = match room_value.get("stream_url") {
        Some(v) if !v.is_null() => v.clone(),
        _ => return Vec::new(),
    };
    let mut named: HashMap<String, (String, Option<u64>, Option<String>)> = HashMap::new();
    if let Some(opts) = su
        .pointer("/live_core_sdk_data/pull_data/options/qualities")
        .and_then(|v| v.as_array())
    {
        for q in opts {
            let key = q.get("sdk_key").and_then(|v| v.as_str()).unwrap_or("");
            if key.is_empty() {
                continue;
            }
            let nm = q
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let bitrate = q
                .get("v_bit_rate")
                .and_then(|v| v.as_i64())
                .filter(|n| *n > 0)
                .map(|n| n as u64);
            let codec = q
                .get("v_codec")
                .and_then(|v| v.as_str())
                .and_then(normalise_codec);
            named.insert(key.to_string(), (nm, bitrate, codec));
        }
    }
    let sd_text = su
        .pointer("/live_core_sdk_data/pull_data/stream_data")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let sd: Option<serde_json::Value> = if sd_text.is_empty() {
        None
    } else {
        serde_json::from_str(sd_text).ok()
    };
    let mut qualities: Vec<QEntry> = Vec::new();
    if let Some(data_obj) = sd
        .as_ref()
        .and_then(|v| v.get("data"))
        .and_then(|v| v.as_object())
    {
        for (key, val) in data_obj {
            let (nm, bitrate, codec) = named
                .get(key)
                .cloned()
                .unwrap_or_else(|| (String::new(), None, None));
            let mut codec2 = codec;
            let mut bitrate2 = bitrate;
            let main = val.get("main");
            if let Some(sdk) = main
                .and_then(|m| m.get("sdk_params"))
                .and_then(|v| v.as_str())
            {
                if let Ok(sdkv) = serde_json::from_str::<serde_json::Value>(sdk) {
                    if codec2.is_none() {
                        codec2 = sdkv
                            .get("VCodec")
                            .and_then(|v| v.as_str())
                            .and_then(normalise_codec);
                    }
                    if bitrate2.is_none() {
                        bitrate2 = sdkv
                            .get("vbitrate")
                            .and_then(|v| v.as_i64())
                            .filter(|n| *n > 0)
                            .map(|n| n as u64);
                    }
                }
            }
            let flv = main
                .and_then(|m| m.get("flv"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| {
                    if key == "ao" {
                        strip_only_audio(s)
                    } else {
                        s.to_string()
                    }
                });
            let hls = main
                .and_then(|m| m.get("hls"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());
            qualities.push(QEntry {
                key: key.clone(),
                name: quality_name(key, Some(&nm)),
                rank: quality_rank(key),
                bitrate: bitrate2,
                codec: codec2,
                flv,
                hls,
            });
        }
    }
    // Merge pull maps for keys stream_data did not cover.
    let flv_map = su.get("flv_pull_url").and_then(|v| v.as_object()).cloned();
    let hls_map = su
        .get("hls_pull_url_map")
        .and_then(|v| v.as_object())
        .cloned();
    let mut extra: Vec<String> = Vec::new();
    if let Some(m) = &flv_map {
        for k in m.keys() {
            if !qualities.iter().any(|q| q.key == *k) {
                extra.push(k.clone());
            }
        }
    }
    if let Some(m) = &hls_map {
        for k in m.keys() {
            if !qualities.iter().any(|q| q.key == *k) && !extra.contains(k) {
                extra.push(k.clone());
            }
        }
    }
    for key in &extra {
        let flv = flv_map
            .as_ref()
            .and_then(|m| m.get(key))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let hls = hls_map
            .as_ref()
            .and_then(|m| m.get(key))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        qualities.push(QEntry {
            key: key.clone(),
            name: quality_name(key, None),
            rank: quality_rank(key),
            bitrate: None,
            codec: None,
            flv,
            hls,
        });
    }
    // Fake-tier filter: drop higher tier sharing unique segment with lower seen tier.
    qualities.sort_by_key(|q| q.rank);
    let mut seen_seg: HashSet<String> = HashSet::new();
    qualities.retain(|q| {
        let url = q.flv.as_deref().or(q.hls.as_deref()).unwrap_or("");
        if url.is_empty() || q.key.eq_ignore_ascii_case("ao") || q.rank < 0 {
            return true;
        }
        let seg = unique_segment(url);
        if seen_seg.contains(&seg) {
            return false;
        }
        seen_seg.insert(seg);
        true
    });
    qualities.sort_by_key(|q| std::cmp::Reverse(q.rank));
    let mut seen_urls: HashSet<String> = HashSet::new();
    let mut streams: Vec<Stream> = Vec::new();
    let mut push = |streams: &mut Vec<Stream>, q: &QEntry, format: Format, url: &str| {
        if url.is_empty() {
            return;
        }
        let url = strip_reflow_tag(url);
        let url = https_url(&url);
        if !seen_urls.insert(url.clone()) {
            return;
        }
        streams.push(Stream {
            quality: Quality {
                name: q.name.clone(),
                rank: q.rank,
                bitrate_bps: q.bitrate,
                codec: q.codec.clone(),
            },
            line: host_of(&url),
            format,
            url,
            headers: headers.clone(),
        });
    };
    for q in &qualities {
        if let Some(f) = &q.flv {
            push(&mut streams, q, Format::Flv, f);
        }
        if let Some(h) = &q.hls {
            push(&mut streams, q, Format::Hls, h);
        }
    }
    // Secondary orientation runs the same fake-tier dedupe as main tiers:
    // seed seen segments from kept main tiers, drop a pull entry whose
    // segment already appeared (including among earlier pull entries).
    let mut pd_seen: HashSet<String> = seen_seg;
    let mut pd_extra: Vec<QEntry> = Vec::new();
    if let Some(pds) = su.get("pull_datas").and_then(|v| v.as_object()) {
        for (_k, v) in pds {
            if let Some(sd2) = v.get("stream_data").and_then(|x| x.as_str()) {
                if let Ok(sdv) = serde_json::from_str::<serde_json::Value>(sd2) {
                    if let Some(obj) = sdv.get("data").and_then(|x| x.as_object()) {
                        for (key, val) in obj {
                            let main = val.get("main");
                            let qq = QEntry {
                                key: key.clone(),
                                name: quality_name(key, None),
                                rank: quality_rank(key),
                                bitrate: None,
                                codec: None,
                                flv: main
                                    .and_then(|m| m.get("flv"))
                                    .and_then(|x| x.as_str())
                                    .filter(|s| !s.is_empty())
                                    .map(|s| s.to_string()),
                                hls: main
                                    .and_then(|m| m.get("hls"))
                                    .and_then(|x| x.as_str())
                                    .filter(|s| !s.is_empty())
                                    .map(|s| s.to_string()),
                            };
                            let url = qq.flv.as_deref().or(qq.hls.as_deref()).unwrap_or("");
                            let skip = !url.is_empty()
                                && !qq.key.eq_ignore_ascii_case("ao")
                                && qq.rank >= 0
                                && !pd_seen.insert(unique_segment(url));
                            if !skip {
                                pd_extra.push(qq);
                            }
                        }
                    }
                }
            }
        }
    }
    for q in &pd_extra {
        if let Some(f) = &q.flv {
            push(&mut streams, q, Format::Flv, f);
        }
        if let Some(h) = &q.hls {
            push(&mut streams, q, Format::Hls, h);
        }
    }
    streams
}

fn parse_room(
    room_value: &serde_json::Value,
    user_value: Option<&serde_json::Value>,
    web_rid_in: &str,
    headers: &HashMap<String, String>,
) -> Result<RoomInfo, Error> {
    let status = room_value.get("status").and_then(|v| v.as_i64());
    let finish_time = room_value
        .get("finish_time")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let start_time = room_value
        .get("start_time")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    // NOTE: reflow sets finish_time==start_time even while live (verified
    // 2026-12-16), so biliup finish_time>0 guard must not apply to reflow
    // payloads. Enter payloads omit finish_time entirely; ended rooms use
    // status 4. Treat replay markers on stream URLs as the replay signal.
    let live = status == Some(2);
    let _ = (finish_time, start_time);
    let live_status = if live {
        LiveStatus::Live
    } else {
        LiveStatus::Offline
    };
    let title = room_value
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let owner = room_value.get("owner");
    let streamer = owner
        .and_then(|o| o.get("nickname"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| {
            user_value
                .and_then(|u| u.get("nickname"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
        })
        .unwrap_or_default();
    let web_rid_out = owner
        .and_then(|o| o.get("web_rid"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| {
            owner
                .and_then(|o| o.get("webRid"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
        });
    let room_id_out = web_rid_out
        .clone()
        .unwrap_or_else(|| web_rid_in.to_string());
    let cover = first_url(room_value.pointer("/cover/url_list"));
    let viewers = room_value
        .pointer("/room_view_stats/display_value")
        .and_then(|v| v.as_i64())
        .filter(|n| *n > 0)
        .map(|n| n as u64)
        .or_else(|| {
            room_value
                .get("user_count")
                .and_then(|v| v.as_i64())
                .filter(|n| *n > 0)
                .map(|n| n as u64)
        });
    let category = room_value
        .get("category")
        .and_then(|v| {
            v.as_str().map(|s| s.to_string()).or_else(|| {
                v.get("name")
                    .and_then(|x| x.as_str())
                    .map(|s| s.to_string())
            })
        })
        .filter(|s| !s.is_empty());
    let sec_uid = user_value
        .and_then(|u| u.get("sec_uid"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .or_else(|| {
            owner
                .and_then(|o| o.get("sec_uid"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
        });
    let room = Room {
        platform: "douyin".into(),
        room_id: room_id_out,
        web_url: format!("https://live.douyin.com/{}", web_rid_in),
        title,
        streamer,
        live_status,
        viewers,
        category,
        cover,
    };
    let streams = if live {
        collect_streams(room_value, headers)
    } else {
        Vec::new()
    };
    Ok(RoomInfo {
        room,
        sec_uid,
        web_rid_out,
        streams,
        wall: false,
    })
}

fn stream_headers(cookie: &str, web_rid: &str) -> HashMap<String, String> {
    let mut h = HashMap::new();
    h.insert("User-Agent".into(), USER_AGENT.into());
    h.insert(
        "Referer".into(),
        if web_rid.is_empty() {
            "https://live.douyin.com/".to_string()
        } else {
            format!("https://live.douyin.com/{}", web_rid)
        },
    );
    if !cookie.is_empty() {
        h.insert("Cookie".into(), cookie.to_string());
    }
    h
}

fn check_status(status: u16, body: &str, step: &'static str) -> Result<(), Error> {
    match status {
        200..=299 => Ok(()),
        401 => Err(Error::CredentialsInvalid(format!("{} returned 401", step))),
        403 | 412 => Err(Error::RateLimited(format!(
            "{} returned {} (possible risk control): {}",
            step,
            status,
            snippet(body)
        ))),
        404 => Err(Error::RoomNotFound(format!("{} returned 404", step))),
        429 => Err(Error::RateLimited(format!("{} returned 429", step))),
        500..=599 => Err(Error::NetworkUnreachable(format!(
            "{} returned {}",
            step, status
        ))),
        _ => Err(Error::platform_changed(
            step,
            format!("HTTP {}: {}", status, snippet(body)),
        )),
    }
}
async fn fetch_ttwid(session: &Session) -> Option<String> {
    let body = serde_json::json!({"region": "cn", "aid": 6383, "needFid": false, "service": "https://www.douyin.com", "union": true, "fid": ""}).to_string();
    let resp = session
        .transport
        .send(&Request {
            method: "POST".into(),
            url: UNION_REGISTER_URL.into(),
            headers: vec![
                ("User-Agent".into(), USER_AGENT.into()),
                ("Content-Type".into(), "application/json".into()),
            ],
            body: Some(body),
        })
        .await
        .ok()?;
    for (k, v) in &resp.headers {
        if k.eq_ignore_ascii_case("set-cookie") {
            if let Some(tt) = v
                .split(';')
                .next()
                .and_then(|c| c.trim().strip_prefix("ttwid="))
            {
                if !tt.is_empty() {
                    return Some(tt.to_string());
                }
            }
        }
    }
    None
}

fn gen_verify_fp(session: &Session) -> String {
    const BASE36: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    const BASE: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let mut n = session.clock.now_millis();
    let mut rev: Vec<u8> = Vec::new();
    if n == 0 {
        rev.push(b'0');
    }
    while n > 0 {
        rev.push(BASE36[(n % 36) as usize]);
        n /= 36;
    }
    let base36: String = rev.iter().rev().map(|b| *b as char).collect();
    let mut uuid = String::with_capacity(36);
    for i in 0..36 {
        let c = match i {
            8 | 13 | 18 | 23 => '_',
            14 => '4',
            19 => {
                let r = (session.rng.next_u64() % 62) as usize;
                BASE[((r & 3) | 8) % 62] as char
            }
            _ => BASE[(session.rng.next_u64() % 62) as usize] as char,
        };
        uuid.push(c);
    }
    format!("verify_{}_{}", base36, uuid)
}

impl Douyin {
    async fn enter(
        &self,
        session: &Session,
        web_rid: &str,
        cookie: &str,
    ) -> Result<Option<RoomInfo>, Error> {
        let params: Vec<(String, String)> = vec![
            ("aid".into(), "6383".into()),
            ("app_name".into(), "douyin_web".into()),
            ("live_id".into(), "1".into()),
            ("device_platform".into(), "web".into()),
            ("language".into(), "zh-CN".into()),
            ("browser_language".into(), "zh-CN".into()),
            ("browser_platform".into(), "Win32".into()),
            ("browser_name".into(), "Chrome".into()),
            ("browser_version".into(), "142.0.0.0".into()),
            ("web_rid".into(), web_rid.to_string()),
            ("is_need_double_stream".into(), "false".into()),
            ("msToken".into(), ms_token(session.rng.as_ref(), 184)),
        ];
        let query = form_encode(&params);
        let sig = a_bogus(
            &query,
            USER_AGENT,
            session.clock.now_millis(),
            &random_prefix_from_rng(session.rng.as_ref()),
        );
        let url = format!("{}?{}&a_bogus={}", ENTER_URL, query, sig);
        let mut hdrs = vec![
            ("User-Agent".to_string(), USER_AGENT.to_string()),
            (
                "Referer".to_string(),
                format!("https://live.douyin.com/{}", web_rid),
            ),
        ];
        if !cookie.is_empty() {
            hdrs.push(("Cookie".to_string(), cookie.to_string()));
        }
        let resp = session
            .transport
            .send(&Request {
                method: "GET".into(),
                url,
                headers: hdrs,
                body: None,
            })
            .await?;
        check_status(resp.status, &resp.body, "douyin enter")?;
        let body = resp.body.trim();
        if body.is_empty() {
            return Err(Error::platform_changed(
                "douyin enter",
                "empty response (possible risk control / signature rejected)",
            ));
        }
        let v: serde_json::Value = serde_json::from_str(body)
            .map_err(|e| Error::platform_changed("douyin enter", format!("invalid JSON: {}", e)))?;
        let data = v.get("data").cloned().unwrap_or(serde_json::Value::Null);
        if data.is_null() {
            return Err(Error::platform_changed(
                "douyin enter",
                "missing data field",
            ));
        }
        let prompts = data.get("prompts").and_then(|x| x.as_str()).unwrap_or("");
        let enter_mode = data.get("enter_mode").and_then(|x| x.as_i64());
        let rooms = data.get("data").and_then(|x| x.as_array());
        let headers_map = stream_headers(cookie, web_rid);
        if rooms.map(|a| a.is_empty()).unwrap_or(true) {
            if enter_mode == Some(1) {
                // Login wall: no room; caller reflows via user sec_uid.
                let sec = data
                    .pointer("/user/sec_uid")
                    .and_then(|x| x.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                if let Some(s) = sec {
                    let streamer = data
                        .pointer("/user/nickname")
                        .and_then(|x| x.as_str())
                        .unwrap_or("")
                        .to_string();
                    return Ok(Some(RoomInfo {
                        room: Room {
                            platform: "douyin".into(),
                            room_id: web_rid.to_string(),
                            web_url: format!("https://live.douyin.com/{}", web_rid),
                            title: String::new(),
                            streamer,
                            live_status: LiveStatus::Offline,
                            viewers: None,
                            category: None,
                            cover: None,
                        },
                        sec_uid: Some(s),
                        web_rid_out: None,
                        streams: Vec::new(),
                        wall: true,
                    }));
                }
                return Ok(None);
            }
            if prompts == LIVE_ENDED_PROMPT {
                let user = data.get("user");
                let streamer = user
                    .and_then(|u| u.get("nickname"))
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                let sec_uid = user
                    .and_then(|u| u.get("sec_uid"))
                    .and_then(|x| x.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string());
                return Ok(Some(RoomInfo {
                    room: Room {
                        platform: "douyin".into(),
                        room_id: web_rid.to_string(),
                        web_url: format!("https://live.douyin.com/{}", web_rid),
                        title: String::new(),
                        streamer,
                        live_status: LiveStatus::Offline,
                        viewers: None,
                        category: None,
                        cover: None,
                    },
                    sec_uid,
                    web_rid_out: None,
                    streams: Vec::new(),
                    wall: false,
                }));
            }
            if prompts.contains("忙") || prompts.contains("繁忙") || prompts.contains("稍后重试")
            {
                return Err(Error::platform_changed(
                    "douyin enter",
                    format!("request rejected: {}", prompts),
                ));
            }
            if !prompts.is_empty() {
                return Err(Error::RoomNotFound(format!(
                    "douyin room '{}' unavailable: {}",
                    web_rid, prompts
                )));
            }
            // Empty room list with no prompt/mode: still hand sec_uid to the
            // caller so the reflow fallback runs instead of RoomNotFound.
            let sec = data
                .pointer("/user/sec_uid")
                .and_then(|x| x.as_str())
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string());
            if let Some(s) = sec {
                let streamer = data
                    .pointer("/user/nickname")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string();
                return Ok(Some(RoomInfo {
                    room: Room {
                        platform: "douyin".into(),
                        room_id: web_rid.to_string(),
                        web_url: format!("https://live.douyin.com/{}", web_rid),
                        title: String::new(),
                        streamer,
                        live_status: LiveStatus::Offline,
                        viewers: None,
                        category: None,
                        cover: None,
                    },
                    sec_uid: Some(s),
                    web_rid_out: None,
                    streams: Vec::new(),
                    wall: true,
                }));
            }
            return Ok(None);
        }
        let room_value = rooms
            .unwrap()
            .first()
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        let user_value = data.get("user").cloned();
        Ok(Some(parse_room(
            &room_value,
            user_value.as_ref(),
            web_rid,
            &headers_map,
        )?))
    }
    async fn reflow(
        &self,
        session: &Session,
        sec_uid: Option<&str>,
        room_id: Option<&str>,
        web_rid: &str,
    ) -> Result<Option<RoomInfo>, Error> {
        let (rid, sec) = match (room_id, sec_uid) {
            (Some(r), _) => (r.to_string(), String::new()),
            (None, Some(s)) => ("2".to_string(), s.to_string()),
            _ => return Ok(None),
        };
        let params: Vec<(String, String)> = vec![
            ("room_id".into(), rid.clone()),
            ("sec_user_id".into(), sec),
            ("type_id".into(), "0".into()),
            ("live_id".into(), "1".into()),
            ("version_code".into(), "99.99.99".into()),
            ("app_id".into(), "1128".into()),
            ("aid".into(), "6383".into()),
            ("verifyFp".into(), gen_verify_fp(session)),
            ("msToken".into(), ms_token(session.rng.as_ref(), 184)),
        ];
        let url = format!("{}?{}", REFLOW_URL, form_encode(&params));
        let hdrs = vec![
            ("User-Agent".to_string(), USER_AGENT.to_string()),
            (
                "Referer".to_string(),
                "https://webcast.amemv.com/".to_string(),
            ),
        ];
        let resp = session
            .transport
            .send(&Request {
                method: "GET".into(),
                url,
                headers: hdrs,
                body: None,
            })
            .await?;
        check_status(resp.status, &resp.body, "douyin reflow")?;
        let body = resp.body.trim();
        if body.is_empty() {
            return Err(Error::platform_changed("douyin reflow", "empty response"));
        }
        let v: serde_json::Value = serde_json::from_str(body).map_err(|e| {
            Error::platform_changed("douyin reflow", format!("invalid JSON: {}", e))
        })?;
        let Some(room_value) = v.pointer("/data/room").cloned() else {
            return Ok(None);
        };
        let headers_map = stream_headers("", web_rid);
        let fallback = if web_rid.is_empty() {
            room_value
                .get("id_str")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .or(if rid == "2" { None } else { Some(rid.as_str()) })
                .unwrap_or("")
        } else {
            web_rid
        };
        let mut ri = parse_room(&room_value, None, fallback, &headers_map)?;
        let shown_id = if ri.web_rid_out.as_deref().is_some_and(|w| !w.is_empty()) {
            ri.web_rid_out.clone().unwrap_or_default()
        } else {
            fallback.to_string()
        };
        ri.room.room_id = shown_id.clone();
        ri.room.web_url = format!("https://live.douyin.com/{}", shown_id);
        // Carry the browser cookie on reflow streams when present.
        for st in &mut ri.streams {
            if !st.headers.contains_key("Cookie") {
                st.headers
                    .insert("Referer".into(), "https://live.douyin.com/".into());
            }
        }
        Ok(Some(ri))
    }
}

#[async_trait]
impl Platform for Douyin {
    fn id(&self) -> &'static str {
        "douyin"
    }
    fn match_url(&self, url: &str) -> Option<String> {
        Self::host_match(url)
    }

    async fn extract(
        &self,
        session: &Session,
        room_id: &str,
        selection: &Selection,
    ) -> Result<Extraction, Error> {
        let mut web_rid = String::new();
        let mut sec_uid: Option<String> = None;
        let mut room_id_direct: Option<String> = None;
        // Full URLs reach here when lib.rs passes a short link through (empty
        // marker) or when the redirect target is handed back unchanged.
        // Follow v.douyin.com redirects inside douyin, then parse whichever
        // target form came back: reflow page, iesdouyin share, or live room.
        let room_id_owned: String;
        let room_id = if room_id.starts_with("http://") || room_id.starts_with("https://") {
            let mut target = room_id.to_string();
            if let Some((rid, sec)) = reflow_keys(room_id) {
                if !rid.is_empty() {
                    room_id_direct = Some(rid);
                }
                if !sec.is_empty() {
                    sec_uid = Some(sec);
                }
            }
            let is_short = target
                .split_once("://")
                .map(|x| x.1)
                .unwrap_or(&target)
                .split('/')
                .next()
                .is_some_and(|h| h.eq_ignore_ascii_case("v.douyin.com"));
            if is_short && room_id_direct.is_none() && sec_uid.is_none() {
                let resp = session
                    .transport
                    .send(&Request {
                        method: "GET".into(),
                        url: target.clone(),
                        headers: vec![("User-Agent".into(), USER_AGENT.into())],
                        body: None,
                    })
                    .await?;
                target = resp.final_url.clone();
                if let Some((rid, sec)) = reflow_keys(&target) {
                    if !rid.is_empty() {
                        room_id_direct = Some(rid);
                    }
                    if !sec.is_empty() {
                        sec_uid = Some(sec);
                    }
                }
                if room_id_direct.is_none() && sec_uid.is_none() {
                    if let Some(u) = Self::host_match(&target) {
                        if !u.is_empty() {
                            room_id_owned = u;
                            &room_id_owned
                        } else {
                            room_id
                        }
                    } else {
                        room_id
                    }
                } else {
                    room_id
                }
            } else if let Some(u) = Self::host_match(room_id) {
                // Direct URL handed to extract (reflow input already parsed
                // above; remaining forms still need their path token):
                // keep the full URL when reflow keys were found, else the
                // matched login token.
                if room_id_direct.is_some() || sec_uid.is_some() || u.is_empty() {
                    room_id
                } else {
                    room_id_owned = u;
                    &room_id_owned
                }
            } else {
                room_id
            }
        } else {
            room_id
        };
        let (kind, value) = if !web_rid.is_empty() || sec_uid.is_some() || room_id_direct.is_some()
        {
            ("", String::new())
        } else if room_id.starts_with("http://") || room_id.starts_with("https://") {
            // Full URL arrived without reflow keys (e.g. an iesdouyin share
            // target handed through): parse its path token now.
            match Self::host_match(room_id).and_then(|u| normalise(&u)) {
                Some(pair) => pair,
                None => {
                    return Err(Error::UnsupportedInput(format!(
                        "douyin: cannot parse room token '{}'",
                        room_id
                    )))
                }
            }
        } else {
            normalise(room_id).ok_or_else(|| {
                Error::UnsupportedInput(format!("douyin: cannot parse room token '{}'", room_id))
            })?
        };
        match kind {
            "web_rid" => web_rid = value.clone(),
            "room_id" => room_id_direct = Some(value.clone()),
            "sec_uid" => sec_uid = Some(value.clone()),
            "unique" => {
                let page = format!("https://live.douyin.com/{}", value);
                let resp = session
                    .transport
                    .send(&Request {
                        method: "GET".into(),
                        url: page,
                        headers: vec![("User-Agent".into(), USER_AGENT.into())],
                        body: None,
                    })
                    .await?;
                let fin = if resp.final_url.is_empty() {
                    resp.body.clone()
                } else {
                    resp.final_url.clone()
                };
                if let Some((rid, sec)) = reflow_keys(&fin) {
                    if !rid.is_empty() {
                        room_id_direct = Some(rid);
                    }
                    if !sec.is_empty() {
                        sec_uid = Some(sec);
                    }
                } else if let Some(u) = Self::host_match(&fin) {
                    if let Some((k2, v2)) = normalise(&u) {
                        match k2 {
                            "web_rid" => web_rid = v2,
                            "room_id" => room_id_direct = Some(v2),
                            "sec_uid" => sec_uid = Some(v2),
                            _ => {}
                        }
                    }
                }
                if web_rid.is_empty() && room_id_direct.is_none() && sec_uid.is_none() {
                    return Err(Error::platform_changed(
                        "douyin resolve",
                        "unique_id redirect did not yield a room id",
                    ));
                }
            }
            _ => {}
        }
        let cred = session
            .credentials
            .get("douyin")
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        let mut cookie = String::new();
        if !cred.is_empty() {
            cookie = cred.clone();
            if !cookie.ends_with(';') {
                cookie.push(';');
            }
        }
        if !cookie.contains("ttwid=") {
            let ttwid = fetch_ttwid(session)
                .await
                .unwrap_or_else(|| DEFAULT_TTWID.to_string());
            cookie.push_str(&format!("ttwid={};", ttwid));
        }
        if !cookie.contains("odin_ttid=") {
            cookie.push_str(&format!(
                "odin_ttid={};",
                hex_from_rng(session.rng.as_ref(), 160)
            ));
        }
        if !cookie.contains("__ac_nonce=") {
            cookie.push_str(&format!(
                "__ac_nonce={};",
                hex_from_rng(session.rng.as_ref(), 21)
            ));
        }
        let cookie = cookie.trim_end_matches(';').to_string();
        let mut last_err: Option<Error> = None;
        let mut info: Option<RoomInfo> = None;
        if !web_rid.is_empty() {
            match self.enter(session, &web_rid, &cookie).await {
                Ok(Some(ri)) => {
                    if ri.sec_uid.is_some() && sec_uid.is_none() {
                        sec_uid = ri.sec_uid.clone();
                    }
                    // Login-wall sentinel has no streams and Offline status;
                    // keep it only so reflow below can upgrade it.
                    info = Some(ri);
                }
                Ok(None) => {}
                Err(e) => last_err = Some(e),
            }
        }
        let enter_live_no_streams = info
            .as_ref()
            .map(|i| i.room.live_status == LiveStatus::Live && i.streams.is_empty())
            .unwrap_or(false);
        let enter_is_wall = info.as_ref().map(|i| i.wall).unwrap_or(false);
        // Reflow only when enter gave no room (Ok(None)/wall) or a live room
        // without streams. Never reflow a web_rid after an enter error, and
        // never reflow a bare web_rid (reflow keys on sec_uid/room_id).
        let may_reflow = last_err.is_none()
            && (info.is_none() || enter_live_no_streams || enter_is_wall)
            && (sec_uid.is_some() || room_id_direct.is_some());
        if may_reflow {
            let sec_arg = if room_id_direct.is_none() {
                sec_uid.as_deref()
            } else {
                None
            };
            match self
                .reflow(session, sec_arg, room_id_direct.as_deref(), &web_rid)
                .await
            {
                Ok(Some(ri)) => {
                    if ri.room.live_status == LiveStatus::Live
                        || !ri.streams.is_empty()
                        || info.is_none()
                        || enter_is_wall
                    {
                        info = Some(ri);
                    }
                }
                Ok(None) => {}
                Err(e) => {
                    if last_err.is_none() {
                        last_err = Some(e);
                    }
                }
            }
        }
        let info = match info {
            Some(i) => i,
            None => {
                return Err(last_err.unwrap_or_else(|| {
                    Error::RoomNotFound(format!("douyin room '{}' not found", room_id))
                }))
            }
        };
        let mut streams = info.streams;
        if let Selection::One(filter) = selection {
            if info.room.live_status != LiveStatus::Live {
                streams = vec![];
            } else {
                let filtered = filter.apply_filter(streams.clone());
                if filtered.is_empty() {
                    return Err(Error::NoMatch(format!(
                        "douyin {}: no stream matches quality={:?} line={:?} format={:?}",
                        room_id, filter.quality, filter.line, filter.format
                    )));
                }
                streams = filtered;
            }
        }
        Ok(Extraction {
            schema_version: SCHEMA_VERSION,
            room: info.room,
            streams,
        })
    }
}
#[cfg(test)]
mod unit_tests {
    use super::*;

    // Known answers from streamget ab_sign.py (MIT), run offline with time
    // pinned to 1700000000.123s and the reference fixed random prefix.
    // Command: python -I vectors.py <scratch> (ab_sign.py from streamget main).
    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{:02x}", b)).collect()
    }

    #[test]
    fn sm3_known_answers() {
        assert_eq!(
            hex(&sm3(b"")),
            "1ab21d8355cfa17f8e61194831e81a8f22bec8c728fefb747ed035eb5082aa2b"
        );
        assert_eq!(
            hex(&sm3(b"abc")),
            "66c7f0f462eeedd9d1f2d46bdc10e4e24167c4875cf2f7a2297da02b8f4ba8e0"
        );
        assert_eq!(
            hex(&sm3(b"cus")),
            "417d9419cff0742bacd41b07de88334d86546560873f7912a6adcbe82b8161bf"
        );
        assert_eq!(
            hex(&sm3(b"a longer test string for sm3 hashing 1234567890")),
            "f934108f0e7cf7ab575b4175311c40effaa11f9784b63ab37e1039e22f6a481c"
        );
    }

    #[test]
    fn abogus_known_answer_fixed_time_and_prefix() {
        let ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";
        let q = "aid=6383&app_name=douyin_web&live_id=1&device_platform=web&language=zh-CN&browser_language=zh-CN&browser_platform=Win32&browser_name=Chrome&browser_version=142.0.0.0&web_rid=68621666216&is_need_double_stream=false&msToken=abc";
        let got = a_bogus(q, ua, 1700000000123, &fixed_random_prefix());
        assert_eq!(got, "E7mhBmg6mEVNgf6X56KLfY3q6IH3Y5QI0HViMD2fCVV1qL39HMTa9exoIBGvXwjjwG/-IeYjy4hbO3xprQAjM36UHWwEUdQ2mgWkKl5Q5I0j53iruyRDntmF4vj3SFlm5XNAEOk0y75rKb70Woqe-vIlO62-zo0/9RR=");
    }

    #[test]
    fn abogus_known_answer_empty_query() {
        let ua = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";
        let got = a_bogus("", ua, 1700000000123, &fixed_random_prefix());
        assert_eq!(got, "E7mhBmg6mEVNgf6X56KLfY3q6fe3Y5QI0HViMD2fvxV1qL39HMTa9exoIBGvXwjjwG/-IeYjy4hbO3xprQAjM36UHWwEUdQ2mgWkKl5Q5I0j53iruyRDntmF4vj3SFlm5XNAEOk0y75rKb70Woqe-vIlO62-zo0/9Xu=");
    }

    #[test]
    fn web_rid_url_forms() {
        assert_eq!(
            normalise("68621666216"),
            Some(("web_rid", "68621666216".to_string()))
        );
        assert_eq!(
            normalise("live/68621666216"),
            Some(("web_rid", "68621666216".to_string()))
        );
        assert_eq!(
            normalise("+68621666216"),
            Some(("web_rid", "68621666216".to_string()))
        );
        assert_eq!(
            normalise("7376429659866598196"),
            Some(("room_id", "7376429659866598196".to_string()))
        );
    }
}
