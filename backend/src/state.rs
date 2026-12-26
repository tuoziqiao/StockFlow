use crate::{config::Session, error::*};
use sqlx::SqlitePool;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::sync::Semaphore;

pub type App = Arc<State>;
pub struct State {
    pub db: SqlitePool,
    pub host: String,
    pub brand: Arc<std::sync::RwLock<String>>,
    pub session: Session,
    pub setup: Arc<Mutex<Option<String>>>,
    pub dummy: String,
    pub workers: Arc<Semaphore>,
    pub dev: bool,
    pub limits: Mutex<HashMap<String, (Instant, u32)>>,
}
impl State {
    pub fn throttle(&self, key: String, max: u32) -> Result<()> {
        let mut limits = self.limits.lock().map_err(|_| INTERNAL)?;
        limits.retain(|_, (start, _)| start.elapsed().as_secs() < 60);
        let entry = limits.entry(key).or_insert((Instant::now(), 0));
        if entry.1 >= max {
            return Err(ApiError(
                axum::http::StatusCode::TOO_MANY_REQUESTS,
                "RATE_LIMIT",
                "尝试过于频繁，请稍后重试",
            ));
        }
        entry.1 += 1;
        Ok(())
    }
}
