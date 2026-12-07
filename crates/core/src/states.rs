//! Status enums for jobs, job items and M4B builds (architecture §8.2).
//!
//! Only the values live here, so `n2a-store` can persist them. The transition rules belong
//! to `n2a-jobs`.

use serde::{Deserialize, Serialize};

macro_rules! status_enum {
    ($(#[$m:meta])* $name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($variant),+ }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            /// The stable persisted string.
            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $text),+ }
            }

            pub fn parse(s: &str) -> Option<$name> {
                match s { $($text => Some($name::$variant),)+ _ => None }
            }
        }
    };
}

status_enum!(
    /// State of a conversion job.
    JobStatus {
        Queued => "queued",
        Running => "running",
        Paused => "paused",
        Completed => "completed",
        CompletedWithFailures => "completed_with_failures",
        Cancelled => "cancelled",
        Blocked => "blocked",
    }
);

status_enum!(
    /// State of one section within a job.
    ItemStatus {
        Pending => "pending",
        Running => "running",
        Completed => "completed",
        Failed => "failed",
    }
);

status_enum!(
    /// State of an M4B build.
    BuildStatus {
        Running => "running",
        Completed => "completed",
        Failed => "failed",
    }
);

impl JobStatus {
    /// Non-terminal: the job still occupies its book's single active slot.
    /// `Blocked` counts, because it resumes after the user fixes the cause.
    pub fn is_active(self) -> bool {
        matches!(
            self,
            JobStatus::Queued | JobStatus::Running | JobStatus::Paused | JobStatus::Blocked
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_round_trip_and_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for &s in JobStatus::ALL {
            assert!(seen.insert(s.as_str()));
            assert_eq!(JobStatus::parse(s.as_str()), Some(s));
            assert_eq!(
                serde_json::to_string(&s).expect("json"),
                format!("\"{}\"", s.as_str())
            );
        }
        for &s in ItemStatus::ALL {
            assert_eq!(ItemStatus::parse(s.as_str()), Some(s));
        }
        for &s in BuildStatus::ALL {
            assert_eq!(BuildStatus::parse(s.as_str()), Some(s));
        }
        assert_eq!(JobStatus::parse("nope"), None);
    }

    #[test]
    fn active_states() {
        let active: Vec<_> = JobStatus::ALL
            .iter()
            .copied()
            .filter(|s| s.is_active())
            .collect();
        assert_eq!(
            active,
            vec![
                JobStatus::Queued,
                JobStatus::Running,
                JobStatus::Paused,
                JobStatus::Blocked
            ]
        );
    }
}
