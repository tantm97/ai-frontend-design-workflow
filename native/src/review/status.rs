//! The statuses of a review comment and the moves between them, in one place. The strings are
//! the ones written to `.dfw/reviews/<session>.json` and printed by the CLI; they never change.

/// A comment's status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Open,
    Acknowledged,
    Fixed,
    Resolved,
    Reopened,
    Dismissed,
}

impl Status {
    /// Every status, in the order messages list them.
    pub const ALL: [Status; 6] = [
        Status::Open,
        Status::Acknowledged,
        Status::Fixed,
        Status::Resolved,
        Status::Reopened,
        Status::Dismissed,
    ];

    /// The name on disk and in the CLI.
    pub const fn as_str(self) -> &'static str {
        match self {
            Status::Open => "open",
            Status::Acknowledged => "acknowledged",
            Status::Fixed => "fixed",
            Status::Resolved => "resolved",
            Status::Reopened => "reopened",
            Status::Dismissed => "dismissed",
        }
    }

    /// `None` for a name that is not a status (a hand-edited file): it counts in no group and
    /// cannot move.
    pub fn parse(name: &str) -> Option<Status> {
        Status::ALL.into_iter().find(|s| s.as_str() == name)
    }

    /// The statuses this one may move to. "fixed" means the agent applied a change; only the
    /// user resolves (checked where the move is made).
    pub const fn next(self) -> &'static [Status] {
        match self {
            Status::Open | Status::Reopened => {
                &[Status::Acknowledged, Status::Fixed, Status::Dismissed]
            }
            Status::Acknowledged => &[Status::Fixed, Status::Dismissed],
            Status::Fixed => &[Status::Resolved, Status::Reopened],
            Status::Resolved | Status::Dismissed => &[Status::Reopened],
        }
    }

    /// Neither fixed nor closed: open, acknowledged or reopened. Whose turn it is: [`is_answered`].
    pub const fn is_active(self) -> bool {
        matches!(self, Status::Open | Status::Acknowledged | Status::Reopened)
    }
}

/// The status of a comment record (`None` when missing or unknown).
pub fn of(comment: &serde_json::Value) -> Option<Status> {
    comment
        .get(field::STATUS)
        .and_then(serde_json::Value::as_str)
        .and_then(Status::parse)
}

/// Whether the agent answered a comment (or asked something) and the person has not said anything
/// since: an active comment whose last thread line is the agent's and changed no status. It waits for
/// the person, as a fixed one does. Derived, never stored; `isAnswered` in the Studio's model.js is the
/// same rule (`tests/fixtures/answered-comments.json` holds both to it).
pub fn is_answered(comment: &serde_json::Value) -> bool {
    let last = comment
        .get(field::THREAD)
        .and_then(serde_json::Value::as_array)
        .and_then(|thread| thread.last());
    of(comment).is_some_and(Status::is_active)
        && comment.get(field::DRAFT) != Some(&serde_json::Value::Bool(true))
        && last.is_some_and(|line| {
            line.get(field::BY).and_then(serde_json::Value::as_str) == Some(by::CLAUDE)
                && crate::core::js::truthy_value(line.get(field::STATUS)).is_none()
        })
}

/// Whether the next move on a comment is the agent's: active, and not answered.
pub fn waits_for_agent(comment: &serde_json::Value) -> bool {
    of(comment).is_some_and(Status::is_active) && !is_answered(comment)
}

/// The statuses a comment may move to: those of its status, and resolved from an answered one.
pub fn next_of(comment: &serde_json::Value) -> Option<Vec<Status>> {
    let mut next = of(comment)?.next().to_vec();
    if is_answered(comment) {
        next.push(Status::Resolved);
    }
    Some(next)
}

/// Whether the user is done with a comment. One whose status is not one of the statuses (or that is
/// not an object) is not known to be closed (`errors.md` E7).
pub fn is_closed(comment: &serde_json::Value) -> bool {
    matches!(of(comment), Some(Status::Resolved | Status::Dismissed))
}

/// The names of `statuses`, joined by ", " (for messages).
pub fn names(statuses: &[Status]) -> String {
    statuses
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Field names of a comment record.
pub mod field {
    pub const ID: &str = "id";
    pub const DESIGN_VERSION: &str = "designVersion";
    /// The design file the comment is on, relative to the project.
    pub const FILE: &str = "file";
    /// What the comment points at: `dfwId`, `selector`, `source`.
    pub const TARGET: &str = "target";
    /// `file:line` (or `file:line:col`) of the target, inside [`TARGET`].
    pub const SOURCE: &str = "source";
    /// The comment's text.
    pub const COMMENT: &str = "comment";
    pub const STATUS: &str = "status";
    /// The replies and status changes, oldest first.
    pub const THREAD: &str = "thread";
    /// Who posted the comment (`dfw-studio`, `dfw-live`, a Penpot bridge).
    pub const PROVIDER: &str = "provider";
    /// The `data-insp-path` of a live comment's element, inside [`TARGET`].
    pub const INSP_PATH: &str = "inspPath";
    pub const UPDATED_AT: &str = "updatedAt";
    pub const CREATED_AT: &str = "createdAt";
    /// Where on the canvas the comment was made: screen, variant, breakpoint, state, theme.
    pub const SCREEN: &str = "screen";
    pub const VARIANT: &str = "variant";
    pub const BREAKPOINT: &str = "breakpoint";
    pub const STATE: &str = "state";
    pub const THEME: &str = "theme";
    /// The screenshot file of the comment, relative to the project.
    pub const SCREENSHOT: &str = "screenshot";
    /// How the comment was closed: `{ at, by, note, evidence }`.
    pub const RESOLUTION: &str = "resolution";
    /// `true` while a Studio draft waits for the user's "Send to AI".
    pub const DRAFT: &str = "draft";
    /// When a draft was sent.
    pub const SENT_AT: &str = "sentAt";
    /// In the Studio's answer only, never stored: whether the agent was given the comment's
    /// current state.
    pub const DELIVERED: &str = "delivered";
    /// In `dfw comments list --json` only, never stored: the agent answered and the user has the
    /// next word ([`super::is_answered`]).
    pub const ANSWERED: &str = "answered";
    /// The page of the running app a live comment is on.
    pub const URL: &str = "url";
    /// The id of the review session a comment was posted in (in what the commands print).
    pub const SESSION: &str = "session";

    /* inside [`TARGET`] */
    /// The `data-dfw-id` of the element.
    pub const DFW_ID: &str = "dfwId";
    /// Which of the elements with the same [`DFW_ID`], as "2 of 3".
    pub const INSTANCE: &str = "instance";
    /// The element has no id of its own, or shares it: `dfwId` is then not enough to find it.
    pub const EXACT: &str = "exact";
    /// The element is the whole page: its shell or its body.
    pub const WHOLE: &str = "whole";
    /// The words in the element.
    pub const TEXT: &str = "text";
    /// A CSS selector of the element, when it has no dfw id.
    pub const SELECTOR: &str = "selector";
    /// The component master the element is an instance of.
    pub const COMPONENT: &str = "component";
    /// The user answers the Studio's question which idea it shall be ([`super::idea_ask`]).
    pub const IDEA: &str = "idea";

    /* one line of [`THREAD`], and the [`RESOLUTION`] */
    pub const AT: &str = "at";
    /// Who wrote the line ([`super::by`]).
    pub const BY: &str = "by";
    pub const MESSAGE: &str = "message";
    /// The message of a resolution.
    pub const NOTE: &str = "note";
    /// What shows the fix (a screenshot, a check).
    pub const EVIDENCE: &str = "evidence";

    /* a review session file */
    /// The format of the session file (`1`).
    pub const SCHEMA: &str = "schema";
    pub const STARTED_AT: &str = "startedAt";
    /// When the session ended; a session without it is the open one.
    pub const CLOSED_AT: &str = "closedAt";
    /// The comments of the session, oldest first.
    pub const COMMENTS: &str = "comments";
}

/// The keys of one entry of `.dfw/reviews/.listening.json`, the list of running
/// `dfw comments wait` (an older dfw wrote one such object instead of a list).
pub mod listening {
    /// The process id of the wait.
    pub const PID: &str = "pid";
    /// When the wait started.
    pub const SINCE: &str = "since";
    /// Which wait of its process this is (`<pid>.<n>`): a wait removes only its own entry.
    pub const TOKEN: &str = "token";
}

/// What an answer about the ideas of a screen asks for (`target.idea`).
pub mod idea_ask {
    /// The idea of the comment's variant is the one.
    pub const CHOOSE: &str = "choose";
    /// None of them as they are: combine two, or draw other ones.
    pub const OTHER: &str = "other";
}

/// Who changes a comment (`by` of a thread line). Only [`by::USER`] resolves.
pub mod by {
    pub const USER: &str = "user";
    /// The agent, when the change names no one.
    pub const CLAUDE: &str = "claude";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_unknown_names_are_none() {
        for s in Status::ALL {
            assert_eq!(Status::parse(s.as_str()), Some(s));
        }
        assert_eq!(Status::parse("later"), None);
        assert_eq!(Status::parse("Open"), None);
        assert_eq!(
            names(&Status::ALL),
            "open, acknowledged, fixed, resolved, reopened, dismissed"
        );
    }

    /// The moves of the table this replaced (review/comments.rs `NEXT`), in its order.
    #[test]
    fn transitions_and_groups() {
        use Status::*;
        let from_open = [Acknowledged, Fixed, Dismissed];
        assert_eq!(Open.next(), from_open);
        assert_eq!(Acknowledged.next(), [Fixed, Dismissed]);
        assert_eq!(Fixed.next(), [Resolved, Reopened]);
        assert_eq!(Reopened.next(), from_open);
        assert_eq!(Resolved.next(), [Reopened]);
        assert_eq!(Dismissed.next(), [Reopened]);
        let active: Vec<_> = Status::ALL.into_iter().filter(|s| s.is_active()).collect();
        assert_eq!(names(&active), "open, acknowledged, reopened");
        assert_eq!(
            of(&serde_json::json!({ "status": "fixed" })),
            Some(Status::Fixed)
        );
        assert_eq!(of(&serde_json::json!({ "status": 3 })), None);
    }

    /// The Studio says whose turn it is by the same rule (tests/unit/studio-app-model.test.mjs reads
    /// the same cases).
    #[test]
    fn an_answered_comment_waits_for_the_person() {
        let cases = include_str!("../../../tests/fixtures/answered-comments.json");
        let cases: Vec<serde_json::Value> = serde_json::from_str(cases).unwrap();
        for case in &cases {
            let (comment, why) = (&case["comment"], &case["why"]);
            let answered = is_answered(comment);
            assert_eq!(case["answered"], answered, "{why}");
            let may = next_of(comment).unwrap().contains(&Status::Resolved);
            let fixed = of(comment) == Some(Status::Fixed);
            assert_eq!(may, answered || fixed, "{why}");
        }
    }
}
