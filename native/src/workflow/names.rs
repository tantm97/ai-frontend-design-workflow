//! The names of the workflow's phases and modes, as `.dfw/state.json` and the command line
//! write them. It uses nothing else, so the binary tests include it too
//! (`#[path = "../src/workflow/names.rs"] mod names;`).

/// The phases, in workflow order ([`ALL`](phase::ALL)).
pub mod phase {
    pub const DISCOVERY: &str = "discovery";
    pub const DIRECTION: &str = "direction";
    pub const SYSTEM: &str = "system";
    pub const CONCEPTS: &str = "concepts";
    pub const VERIFY: &str = "verify";
    pub const AUDIT: &str = "audit";
    pub const DONE: &str = "done";
    /// Every phase, in workflow order.
    pub const ALL: [&str; 7] = [DISCOVERY, DIRECTION, SYSTEM, CONCEPTS, VERIFY, AUDIT, DONE];
}

/// The modes, by their full names.
pub mod mode {
    pub const DESIGN: &str = "design";
    pub const EXISTING_PROJECT: &str = "existing-project";
    pub const UI_REFINEMENT: &str = "ui-refinement";
    pub const QUICK_CHANGE: &str = "quick-change";
    pub const REVIEW_ONLY: &str = "review-only";
}

/// The names of 0.6 that 0.7.0 removed. A state file can still hold them (`state::upgrade`), and
/// an agent with older instructions can still say them ([`REMOVED`]).
pub mod old {
    pub const NEW_PRODUCT: &str = "new-product";
    pub const DESIGN_ONLY: &str = "design-only";
    pub const IMPLEMENT_APPROVED: &str = "implement-approved";
    pub const STACK: &str = "stack";
    pub const IMPLEMENT: &str = "implement";
    pub const G3: &str = "G3";
}

/// What a removed word named, as the message starts.
pub mod word_kind {
    pub const PHASE: &str = "Phase";
    pub const GATE: &str = "Gate";
    pub const MODE: &str = "Mode";
}

/// The words of 0.6 that name nothing any more, with what they named. The modes `new-product` and
/// `design-only` are not here: they are aliases of `design`.
pub const REMOVED: [(&str, &str); 5] = [
    (word_kind::PHASE, old::STACK),
    (word_kind::PHASE, old::IMPLEMENT),
    (word_kind::GATE, old::G3),
    (word_kind::MODE, old::IMPLEMENT_APPROVED),
    (word_kind::MODE, old::IMPLEMENT),
];

/// What to say to somebody who uses a removed word; `None` for any other word.
pub fn removed(kind: &str, word: &str) -> Option<String> {
    REMOVED.contains(&(kind, word)).then(|| {
        format!("{kind} \"{word}\" was removed in dfw 0.7.0: dfw no longer leads the coding, the project's own process does. \"dfw handoff\" writes the approved design down for it, \"dfw phase verify\" checks an app against the design, and \"dfw stack set\" records the stack.")
    })
}
