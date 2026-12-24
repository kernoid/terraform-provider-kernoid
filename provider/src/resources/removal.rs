// SPDX-License-Identifier: MIT
//! Accounts at the end: deactivated, which can be undone, or – if the configuration says so – deleted for good.

use kernoid_tofu::{Attribute, Context, Object, Result};

use super::group::stays;
use crate::{
    client::{Api, Client, member},
    common::{self, default_if_null},
};

pub const NAME: &str = "delete_on_destroy";

/// The attribute that says so.
pub fn attribute(what: &str, kept: &str) -> Attribute {
    Attribute::bool(NAME).default(false).describe(format!(
        "Whether destroying {what} – or replacing it – deletes it for good, with {kept}. That cannot be undone. Otherwise \
         it is only deactivated. It takes effect once it has been applied."
    ))
}

/// The server knows nothing of it.
pub fn fill(attributes: &mut Object) {
    default_if_null(attributes, &[(NAME, false.into())]);
}

pub fn wanted(attributes: &Object) -> Result<bool> {
    Ok(attributes.get::<Option<bool>>(NAME)?.unwrap_or(false))
}

/// Destroys an account: `what` it is, `whose` it is, and what is so `kept` if it is only deactivated.
pub async fn account(
    cx: &Context<Client>,
    api: &Api<'_>,
    attributes: &Object,
    what: &str,
    whose: &str,
    kept: &str,
) -> Result<()> {
    let id: String = attributes.get("id")?;
    if let Err(failure) = api.patch(&["accounts", &id], member("active", false)).await {
        return stays(cx, api, failure, &format!("the {what}")).await;
    }
    let shown = common::value(&common::json(attributes.value(whose)));
    let shown = if let kernoid_tofu::Value::String(text) = shown { text } else { String::new() };
    if !wanted(attributes)? {
        cx.warn(
            format!("The {what} is deactivated, not deleted"),
            format!("kernoid keeps the {what} \"{shown}\" ({id}){kept}"),
        );
        return Ok(());
    }
    // A hold, or roles the login has not itself, are reasons kernoid gives; what is done so far can be undone.
    api.delete(&["accounts", &id], &[]).await.map_err(|mut failure| {
        let detail = failure.detail.trim_end_matches('.').to_owned();
        failure.detail = format!("{detail}. The {what} \"{shown}\" ({id}) is deactivated already, and not deleted");
        failure
    })?;
    Ok(())
}
