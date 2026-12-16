use crate::error::Error;
use crate::model::{Extraction, Selection};
use crate::session::Session;
use async_trait::async_trait;

#[async_trait]
pub trait Platform: Send + Sync {
    /// Short id used in platform:room shorthand and error messages, e.g. "twitch".
    fn id(&self) -> &'static str;
    /// Return Some(room identifier) if this URL belongs to this platform.
    fn match_url(&self, url: &str) -> Option<String>;
    async fn extract(
        &self,
        session: &Session,
        room_id: &str,
        selection: &Selection,
    ) -> Result<Extraction, Error>;
}
