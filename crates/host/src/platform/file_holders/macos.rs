//! Who holds a file on macOS: not implemented yet, so Unknown, and whatever
//! reads it degrades to "could not look".

use std::path::Path;

use floti_protocol::Knowable;

use super::{FileHolders, Holder};

pub struct Native;

impl FileHolders for Native {
    fn holders(&self, _path: &Path) -> Knowable<Vec<Holder>> {
        Knowable::Unknown
    }
}
