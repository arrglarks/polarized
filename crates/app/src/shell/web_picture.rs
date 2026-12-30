//! Keeps each map's last picture in the web layout for the UI, which alone
//! knows what is in it (#688 D30, D31).

use super::{Shell, Sink};
use crate::error::CommandError;
use crate::topic::UiMapId;

impl<S: Sink> Shell<S> {
    /// The picture last saved for `map_id`, or `None` if there is none that
    /// can be read.
    pub async fn get_web_picture(&self, map_id: UiMapId) -> Result<Option<String>, CommandError> {
        Ok(self.member(&map_id)?.web_picture().await?)
    }

    /// Saves `picture` as `map_id`'s, in its directory, until the map is
    /// left. It never goes into the map or to a peer.
    pub async fn save_web_picture(
        &self,
        map_id: UiMapId,
        picture: String,
    ) -> Result<(), CommandError> {
        Ok(self.member(&map_id)?.save_web_picture(picture).await?)
    }
}
