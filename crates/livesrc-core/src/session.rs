use crate::transport::Transport;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

pub trait Clock: Send + Sync {
    fn now_secs(&self) -> u64;
}

pub struct SystemClock;
impl Clock for SystemClock {
    fn now_secs(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

pub struct FixedClock(pub u64);
impl Clock for FixedClock {
    fn now_secs(&self) -> u64 {
        self.0
    }
}

pub trait Rng: Send + Sync {
    fn next_u64(&self) -> u64;
}

/// Deterministic RNG for tests: returns a fixed sequence (wrapping LCG seeded once).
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
            rng: Arc::new(FixedRng::new(88172645463325252)),
        }
    }
    pub fn with_clock_rng(mut self, clock: Arc<dyn Clock>, rng: Arc<dyn Rng>) -> Self {
        self.clock = clock;
        self.rng = rng;
        self
    }
}
