//! `maps/<map_id>/web.json`: the last picture of the map in the web layout
//! (#688 D30). The UI writes it and says what is in it, and here it is only
//! text (D31). Local to this member, never shared, and deleted with the map.

use std::path::PathBuf;

use crate::fsutil::{self, Access};
use crate::{MapFiles, StoreError};

const WEB_PICTURE_FILE: &str = "web.json";

impl MapFiles {
    /// The picture last saved, as it was given. One that can't be read counts
    /// as none, as the UI can draw another.
    pub fn read_web_picture(&self) -> Option<String> {
        std::fs::read_to_string(self.web_picture_path()).ok()
    }

    /// Saves `picture` in place of the one before, atomically.
    pub fn write_web_picture(&mut self, picture: &str) -> Result<(), StoreError> {
        let path = self.web_picture_path();
        fsutil::write_atomic(&path, picture.as_bytes(), Access::Normal)
            .map_err(|e| StoreError::io(&path, e))
    }

    fn web_picture_path(&self) -> PathBuf {
        self.dir().join(WEB_PICTURE_FILE)
    }
}
