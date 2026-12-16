use crate::transport::Transport;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub trait Clock: Send + Sync {
    fn now_millis(&self) -> u64;
    fn now_secs(&self) -> u64 {
        self.now_millis() / 1000
    }
}

pub struct SystemClock;
impl Clock for SystemClock {
    fn now_millis(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0)
    }
}

/// Fixed clock for tests; value is milliseconds since epoch.
pub struct FixedClock(pub u64);
impl Clock for FixedClock {
    fn now_millis(&self) -> u64 {
        self.0
    }
}

pub trait Rng: Send + Sync {
    fn next_u64(&self) -> u64;
}

/// Deterministic RNG for tests: wrapping LCG seeded once.
pub struct FixedRng(pub std::sync::Mutex<u64>);
impl FixedRng {
    pub fn new(seed: u64) -> Self {
        Self(std::sync::Mutex::new(seed))
    }
}
impl Rng for FixedRng {
    fn next_u64(&self) -> u64 {
        let mut g = self.0.lock().unwrap();
        *g = g
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *g >> 11
    }
}

/// Non-deterministic RNG for production: LCG seeded from system time + pid, no new crate.
/// shortcut: not cryptographic; upgrade to a CSPRNG if signatures ever need unpredictability beyond uniqueness.
pub struct SystemRng(std::sync::Mutex<u64>);
impl SystemRng {
    pub fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0);
        let anchor = 0u8;
        let seed =
            nanos ^ ((std::process::id() as u64) << 32) ^ ((&raw const anchor as usize) as u64);
        Self(std::sync::Mutex::new(seed ^ 0x9E3779B97F4A7C15))
    }
}
impl Default for SystemRng {
    fn default() -> Self {
        Self::new()
    }
}
impl Rng for SystemRng {
    fn next_u64(&self) -> u64 {
        let mut g = self.0.lock().unwrap();
        *g = g
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *g >> 11
    }
}

/// Session context: transport + credentials + proxy + clock + rng. No global mutable state; Send+Sync.
pub struct Session {
    pub transport: Arc<dyn Transport>,
    pub credentials: std::collections::HashMap<String, String>,
    pub proxy: Option<String>,
    pub clock: Arc<dyn Clock>,
    pub rng: Arc<dyn Rng>,
}

impl Session {
    pub fn new(transport: Arc<dyn Transport>) -> Self {
        Self {
            transport,
            credentials: Default::default(),
            proxy: None,
            clock: Arc::new(SystemClock),
            rng: Arc::new(SystemRng::new()),
        }
    }
    pub fn with_clock_rng(mut self, clock: Arc<dyn Clock>, rng: Arc<dyn Rng>) -> Self {
        self.clock = clock;
        self.rng = rng;
        self
    }
}
