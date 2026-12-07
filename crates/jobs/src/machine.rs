//! The job and item state machines (architecture §8.2) as pure transition functions.

use n2a_core::{ItemStatus, JobStatus};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobCmd {
    /// The worker picks the job up.
    Start,
    /// The user (or a runtime problem) stops it; resume continues.
    Pause,
    /// Back into the queue from Paused, Blocked or Cancelled.
    Resume,
    /// Leave the active queue; resume can bring it back.
    Cancel,
    /// Every item has been handled.
    Finish { failures: bool },
    /// A book-level problem; the queue moves on to the next book.
    Block,
    /// Retry or regenerate on a finished job.
    Requeue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemCmd {
    Start,
    Succeed,
    Fail,
    /// Pause, cancel or a runtime problem: the partial output is discarded.
    Abort,
    Retry,
    Regenerate,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("a {what} that is {from} cannot {action}")]
pub struct TransitionError {
    pub what: &'static str,
    pub from: &'static str,
    pub action: &'static str,
}

pub fn job_next(s: JobStatus, c: JobCmd) -> Result<JobStatus, TransitionError> {
    use JobCmd::*;
    use JobStatus as S;
    let next = match (s, c) {
        (S::Queued, Start) => S::Running,
        (S::Queued, Pause) | (S::Running, Pause) => S::Paused,
        (S::Queued | S::Running | S::Paused | S::Blocked, Cancel) => S::Cancelled,
        (S::Running, Finish { failures: false }) => S::Completed,
        (S::Running, Finish { failures: true }) => S::CompletedWithFailures,
        (S::Queued | S::Running, Block) => S::Blocked,
        (S::Paused | S::Blocked | S::Cancelled, Resume) => S::Queued,
        (S::Completed | S::CompletedWithFailures, Requeue) => S::Queued,
        _ => {
            return Err(TransitionError {
                what: "job",
                from: s.as_str(),
                action: cmd_name(c),
            });
        }
    };
    Ok(next)
}

fn cmd_name(c: JobCmd) -> &'static str {
    match c {
        JobCmd::Start => "start",
        JobCmd::Pause => "pause",
        JobCmd::Resume => "resume",
        JobCmd::Cancel => "cancel",
        JobCmd::Finish { .. } => "finish",
        JobCmd::Block => "be blocked",
        JobCmd::Requeue => "be re-queued",
    }
}

pub fn item_next(s: ItemStatus, c: ItemCmd) -> Result<ItemStatus, TransitionError> {
    use ItemCmd::*;
    use ItemStatus as S;
    let next = match (s, c) {
        (S::Pending, Start) => S::Running,
        (S::Running, Succeed) => S::Completed,
        (S::Running, Fail) => S::Failed,
        (S::Running, Abort) => S::Pending,
        (S::Failed, Retry) => S::Pending,
        (S::Completed, Regenerate) => S::Pending,
        _ => {
            let action = match c {
                Start => "start",
                Succeed => "succeed",
                Fail => "fail",
                Abort => "be aborted",
                Retry => "be retried",
                Regenerate => "be regenerated",
            };
            return Err(TransitionError {
                what: "chapter",
                from: s.as_str(),
                action,
            });
        }
    };
    Ok(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_JOB_CMDS: [JobCmd; 8] = [
        JobCmd::Start,
        JobCmd::Pause,
        JobCmd::Resume,
        JobCmd::Cancel,
        JobCmd::Finish { failures: false },
        JobCmd::Finish { failures: true },
        JobCmd::Block,
        JobCmd::Requeue,
    ];

    #[test]
    fn every_legal_job_transition() {
        use JobCmd::*;
        use JobStatus::*;
        let legal = [
            (Queued, Start, Running),
            (Queued, Pause, Paused),
            (Queued, Cancel, Cancelled),
            (Queued, Block, Blocked),
            (Running, Pause, Paused),
            (Running, Cancel, Cancelled),
            (Running, Finish { failures: false }, Completed),
            (Running, Finish { failures: true }, CompletedWithFailures),
            (Running, Block, Blocked),
            (Paused, Resume, Queued),
            (Paused, Cancel, Cancelled),
            (Blocked, Resume, Queued),
            (Blocked, Cancel, Cancelled),
            (Cancelled, Resume, Queued),
            (Completed, Requeue, Queued),
            (CompletedWithFailures, Requeue, Queued),
        ];
        for (from, cmd, to) in legal {
            assert_eq!(job_next(from, cmd), Ok(to), "{from:?} {cmd:?}");
        }
        // Everything else is rejected.
        let mut rejected = 0;
        for &from in JobStatus::ALL {
            for cmd in ALL_JOB_CMDS {
                if !legal.iter().any(|(f, c, _)| *f == from && *c == cmd) {
                    assert!(
                        job_next(from, cmd).is_err(),
                        "{from:?} {cmd:?} should be illegal"
                    );
                    rejected += 1;
                }
            }
        }
        assert_eq!(
            rejected + legal.len(),
            JobStatus::ALL.len() * ALL_JOB_CMDS.len()
        );
    }

    #[test]
    fn every_legal_item_transition() {
        use ItemCmd::*;
        use ItemStatus::*;
        let legal = [
            (Pending, Start, Running),
            (Running, Succeed, Completed),
            (Running, Fail, Failed),
            (Running, Abort, Pending),
            (Failed, Retry, Pending),
            (Completed, Regenerate, Pending),
        ];
        let cmds = [Start, Succeed, Fail, Abort, Retry, Regenerate];
        for (from, cmd, to) in legal {
            assert_eq!(item_next(from, cmd), Ok(to));
        }
        for &from in ItemStatus::ALL {
            for cmd in cmds {
                if !legal.iter().any(|(f, c, _)| *f == from && *c == cmd) {
                    assert!(item_next(from, cmd).is_err(), "{from:?} {cmd:?}");
                }
            }
        }
    }

    #[test]
    fn completed_audio_is_only_reopened_by_regenerate() {
        for cmd in [
            ItemCmd::Start,
            ItemCmd::Fail,
            ItemCmd::Abort,
            ItemCmd::Retry,
            ItemCmd::Succeed,
        ] {
            assert!(item_next(ItemStatus::Completed, cmd).is_err());
        }
    }

    #[test]
    fn errors_read_as_plain_text() {
        let e = job_next(JobStatus::Completed, JobCmd::Pause).expect_err("illegal");
        assert_eq!(e.to_string(), "a job that is completed cannot pause");
    }
}
