// SPDX-License-Identifier: MIT
//! Who may use whose mail and whose calendars.

use kernoid_tofu::{Attribute, Object, Result, Schema, Value};
use serde_json::{Value as Json, json};

use super::{entry::Entry, group::keys};
use crate::{
    client::{Answer, Api},
    common::{self, id_of, principal, principal_kind},
};

/// The members of a share's body that are its key, as the API calls them.
const WORDS: &[(&str, &str)] = &[
    ("rights", "rights"),
    ("level", "level"),
    ("mailbox", "mailbox"),
    ("collection", "collection"),
    ("grantee_kind", "principal_kind"),
    ("grantee_id", "principal"),
    ("", "principal"),
];

pub struct MailShare;

const MAIL: &[&str] = &["account", "principal_kind", "principal"];
/// The rights of RFC 4314, in kernoid's order.
const RIGHTS: &str = "lrswipkxtea";

impl Entry for MailShare {
    const WHAT: &'static str = "The share with them";
    const KEYS: &'static [&'static str] = MAIL;
    const IDENTITY: &'static [&'static str] = &["tenant", "account", "principal_kind", "principal", "mailbox"];
    const PART: Option<&'static str> = Some("mailbox");
    const NAMES: &'static [&'static str] = &["rights", "send_as"];
    const WORDS: &'static [(&'static str, &'static str)] = WORDS;

    fn schema(&self) -> Schema {
        Schema::new(
            "What an account or a group may do with the mail of an account – most of all of a `kernoid_shared_mailbox` –, \
             or with one of its mailboxes. What the person shares themselves is left alone.",
        )
        .attribute(id_of("account", "The id of the account whose mail it is.").required().replaces())
        .attribute(principal_kind())
        .attribute(principal())
        .attribute(id_of("mailbox", "The id of one mailbox. Without it all its mail is shared.").replaces())
        .attribute(
            Attribute::string("rights")
                .required()
                .check(|value| match value {
                    Value::String(rights)
                        if !rights.is_empty()
                            && *rights
                                == RIGHTS.chars().filter(|right| rights.contains(*right)).collect::<String>() =>
                    {
                        Ok(())
                    }
                    _ => Err(format!("must have letters of {RIGHTS}, each once and in this order")),
                })
                .describe(
                    "Letters of `lrswipkxtea` (RFC 4314), in this order: **l**ook up, **r**ead, keep **s**een, **w**rite \
                     flags, **i**nsert, **p**ost, ma**k**e mailboxes, delete them (**x**), delete messages (**t**), \
                     **e**xpunge, **a**dminister. `lrswite` reads, sorts and deletes.",
                ),
        )
        .attribute(
            Attribute::bool("send_as")
                .default(false)
                .describe("Whether they may send mail from the addresses of the account."),
        )
    }

    async fn read(&self, api: &Api<'_>, attributes: &Object) -> Result<Option<Json>> {
        let [account, kind, principal] = keys(attributes, MAIL)?;
        let mailbox = common::json(attributes.value("mailbox"));
        let wanted = |share: &Json| {
            share["grantee_kind"] == kind.as_str()
                && share["grantee_id"] == principal.as_str()
                && share["mailbox"] == mailbox
        };
        Ok(api.find(&["accounts", &account, "mail", "access"], wanted).await?)
    }

    async fn write(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        let [account, kind, principal] = keys(attributes, MAIL)?;
        let mut share = common::body(attributes, &["mailbox", "rights", "send_as"]);
        share["grantee_kind"] = kind.into();
        share["grantee_id"] = principal.into();
        Ok(api.put(&["accounts", &account, "mail", "access"], Some(&share)).await.map(drop))
    }

    async fn remove(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        let [account, kind, principal] = keys(attributes, MAIL)?;
        let mailbox: Option<String> = attributes.get("mailbox")?;
        let mut query = vec![("grantee_kind", kind.as_str()), ("grantee_id", principal.as_str())];
        query.extend(mailbox.as_deref().map(|mailbox| ("mailbox", mailbox)));
        Ok(api.delete(&["accounts", &account, "mail", "access"], &query).await)
    }
}

pub struct CollectionShare;

const COLLECTION: &[&str] = &["account", "collection", "principal_kind", "principal"];

impl Entry for CollectionShare {
    const WHAT: &'static str = "The share with them";
    const KEYS: &'static [&'static str] = COLLECTION;
    const IDENTITY: &'static [&'static str] = &["tenant", "account", "collection", "principal_kind", "principal"];
    const NAMES: &'static [&'static str] = &["level"];
    const WORDS: &'static [(&'static str, &'static str)] = WORDS;

    fn schema(&self) -> Schema {
        Schema::new(
            "What an account or a group may do with a calendar, a list of tasks or an address book of an account. The \
             data source `kernoid_collection` finds its id. What the person shares themselves is left alone.",
        )
        .attribute(id_of("account", "The id of the account it belongs to.").required().replaces())
        .attribute(
            id_of("collection", "The id of the calendar, the list of tasks or the address book.").required().replaces(),
        )
        .attribute(principal_kind())
        .attribute(principal())
        .attribute(
            Attribute::string("level").required().one_of(&["freebusy", "read", "rsvp", "write", "admin"]).describe(
                "`freebusy` – only when it is taken –, `read`, `rsvp` – and answer invitations –, `write`, or `admin` – \
                 and share it. Each includes the ones before.",
            ),
        )
    }

    async fn read(&self, api: &Api<'_>, attributes: &Object) -> Result<Option<Json>> {
        let [account, collection, kind, principal] = keys(attributes, COLLECTION)?;
        let wanted = |share: &Json| {
            share["collection"] == collection.as_str()
                && share["grantee_kind"] == kind.as_str()
                && share["grantee_id"] == principal.as_str()
        };
        Ok(api.find(&["accounts", &account, "collections", "access"], wanted).await?)
    }

    async fn write(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        let [account, collection, kind, principal] = keys(attributes, COLLECTION)?;
        let level: String = attributes.get("level")?;
        let share = json!({ "grantee_kind": kind, "grantee_id": principal, "level": level });
        Ok(api.put(&["accounts", &account, "collections", &collection, "access"], Some(&share)).await.map(drop))
    }

    async fn remove(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        let [account, collection, kind, principal] = keys(attributes, COLLECTION)?;
        let query = [("grantee_kind", kind.as_str()), ("grantee_id", principal.as_str())];
        Ok(api.delete(&["accounts", &account, "collections", &collection, "access"], &query).await)
    }
}
