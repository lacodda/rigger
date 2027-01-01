//! The line: whose turn it is.

use anyhow::Result;

use super::call::Call;

pub(super) fn queue(call: &Call) -> Result<String> {
    if crate::profile::at_a_desk()? {
        return Ok(crate::desk::render(&crate::desk::now(call.db)?));
    }
    Ok(crate::queue::render(&crate::queue::now(call.db)?))
}
