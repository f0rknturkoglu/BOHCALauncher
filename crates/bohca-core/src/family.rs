//! Games that another person of a Steam Family lets the person play. They are not owned.
use crate::CatalogRecord;

/// What a record says about it: `yes`, `no` if Steam names the person as the owner, or `over`.
pub const SHARED: &str = "family_shared";

impl CatalogRecord {
    pub fn is_shared(&self) -> bool {
        !self.active_owned && self.identities.get(SHARED).is_some_and(|v| v == "yes")
    }
}
