//! The UI's last picture of a map in the web layout, kept in the map's
//! directory (#688 D30). It is a matter of this installation: it never goes
//! into the map or to a peer.

use crate::{Member, MemberError};

impl Member {
    /// The picture last saved. One that can't be read counts as none.
    pub async fn web_picture(&self) -> Result<Option<String>, MemberError> {
        self.with_files(|files| files.read_web_picture()).await
    }

    /// Saves `picture` in place of the one before. Nothing here reads it.
    pub async fn save_web_picture(&self, picture: String) -> Result<(), MemberError> {
        self.with_files(move |files| files.write_web_picture(&picture))
            .await?
            .map_err(MemberError::Store)
    }
}
