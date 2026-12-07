//! Identifier newtypes. Section ids are UUIDv7 so they sort by creation time.

use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! id_type {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
        )]
        #[serde(transparent)]
        pub struct $name(pub Uuid);

        impl $name {
            pub fn new() -> Self {
                Self(Uuid::now_v7())
            }
            pub fn parse(s: &str) -> Option<Self> {
                Uuid::parse_str(s).ok().map(Self)
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

id_type!(SectionId, "Stable identity of a section across edits.");
id_type!(BookId, "Identity of an imported book.");
id_type!(JobId, "Identity of a conversion job.");
id_type!(BuildId, "Identity of an M4B build.");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip_through_strings_and_json() {
        let id = SectionId::new();
        assert_eq!(SectionId::parse(&id.to_string()), Some(id));
        let json = serde_json::to_string(&id).expect("serialize");
        assert_eq!(
            serde_json::from_str::<SectionId>(&json).expect("deserialize"),
            id
        );
        assert!(SectionId::parse("nope").is_none());
    }

    #[test]
    fn new_ids_are_distinct() {
        assert_ne!(BookId::new(), BookId::new());
    }
}
