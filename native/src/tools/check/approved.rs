//! The check of an approved design: whether its files are still the ones the user approved.

use serde_json::Value;

use crate::core::error::DfwError;
use crate::core::js;
use crate::core::level::Level;
use crate::core::paths::Project;
use crate::design::lint::finding;
use crate::workflow::lock::approved_differences;
use crate::workflow::state::{current_approval, field, load_state};

const RULE: &str = "approved-design-changed";

/// One error per difference between the approved design and its lock; `None` without a workflow or
/// while the design is a draft.
pub fn changed_since_approval(root: &Project) -> Result<Option<Vec<Value>>, DfwError> {
    let Some(state) = load_state(root)? else {
        return Ok(None);
    };
    // `check` also runs with a state that has nothing of a design yet.
    if state.get(field::DESIGN).is_none() {
        return Ok(None);
    }
    let Some(found) = approved_differences(root, &state)? else {
        return Ok(None);
    };
    let approval = current_approval(&state)?;
    let version = js::to_string(approval.as_ref().and_then(|a| a.get(field::VERSION)));
    Ok(Some(
        found
            .iter()
            .map(|difference| {
                finding(
                    Level::Error.as_str(),
                    RULE,
                    &difference.file(root),
                    1,
                    format!("Design {version} is approved and is not as it was approved: {difference}. Restore the file from git, or, if the user wants the change, run \"dfw reopen --reason <why>\"."),
                )
            })
            .collect(),
    ))
}
