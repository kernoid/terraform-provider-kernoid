// SPDX-License-Identifier: MIT
//! Further settings of a tenant, each a [rule](super::policy::Rule): there as long as the tenant is, and destroying one
//! sets kernoid's default again.

use kernoid_tofu::{Attribute, Diagnostic, Object, Path, Schema, Type, Value};
use serde_json::{Value as Json, json};

use super::policy::Rule;
use crate::{
    client::{Answer, Api, member},
    common::{self, id_of, is_set, whole},
};

/// How many bytes, if there is a bound.
pub fn bytes(description: &str) -> Attribute {
    Attribute::number("bytes").check(whole(0, i64::MAX)).describe(description)
}

pub struct Language;

impl Rule for Language {
    const IDENTITY: &'static [&'static str] = &["tenant"];
    const NAMES: &'static [&'static str] = &["language"];
    const WORDS: &'static [(&'static str, &'static str)] = &[("", "language")];

    fn schema(&self) -> Schema {
        Schema::new(
            "The language of the emails kernoid writes – invitations, notices – to accounts of a tenant that have chosen \
             none. There is one for a tenant; destroying it sets English, kernoid's default.",
        )
        .attribute(Attribute::string("language").required().one_of(&["en", "de"]).describe("`en` or `de`."))
    }

    fn defaults(&self, _key: &[String]) -> Json {
        json!({ "language": null })
    }

    async fn read(&self, api: &Api<'_>, _key: &[String]) -> Answer<Option<Json>> {
        api.get(&["tenant", "language"]).await
    }

    async fn write(&self, api: &Api<'_>, _key: &[String], rule: &Json) -> Answer<()> {
        api.put(&["tenant", "language"], Some(rule)).await.map(drop)
    }
}

pub struct Quota;

impl Quota {
    fn path(key: &[String]) -> [&'static str; 2] {
        match key[0].as_str() {
            "mail" => ["tenant", "mail-quota"],
            "files" => ["tenant", "files-quota"],
            _ => ["relay", "quota"],
        }
    }
}

impl Rule for Quota {
    const KEYS: &'static [&'static str] = &["service"];
    const IDENTITY: &'static [&'static str] = &["tenant", "service"];
    const NAMES: &'static [&'static str] = &["bytes"];
    const WORDS: &'static [(&'static str, &'static str)] = &[("", "bytes")];

    fn schema(&self) -> Schema {
        Schema::new(
            "How much a tenant may keep. For `mail` and `files` it is what each account may that has no \
             `kernoid_account_quota`; for `relay` it is what all end-to-end encrypted spaces of the tenant may together. \
             There is one for a tenant and a service; destroying it lifts the bound, kernoid's default.",
        )
        .attribute(
            Attribute::string("service")
                .required()
                .replaces()
                .one_of(&["mail", "files", "relay"])
                .describe("`mail`, `files` or `relay`."),
        )
        .attribute(bytes("How many bytes. What is there already stays; more is refused.").required())
    }

    fn defaults(&self, _key: &[String]) -> Json {
        json!({ "bytes": null })
    }

    async fn read(&self, api: &Api<'_>, key: &[String]) -> Answer<Option<Json>> {
        api.get(&Self::path(key)).await
    }

    async fn write(&self, api: &Api<'_>, key: &[String], rule: &Json) -> Answer<()> {
        api.put(&Self::path(key), Some(rule)).await.map(drop)
    }
}

pub struct AccountQuota;

impl Rule for AccountQuota {
    const KEYS: &'static [&'static str] = &["account", "service"];
    const IDENTITY: &'static [&'static str] = &["tenant", "account", "service"];
    const NAMES: &'static [&'static str] = &["bytes"];
    const WORDS: &'static [(&'static str, &'static str)] = &[("account", "account"), ("", "bytes")];

    fn schema(&self) -> Schema {
        Schema::new(
            "How much one account may keep, instead of what `kernoid_quota` says for the accounts of its tenant. A drive \
             has a `quota` of its own. Destroying it lets the tenant's quota hold again.",
        )
        .attribute(id_of("account", "The id of the account, or of a shared mailbox.").required().replaces())
        .attribute(
            Attribute::string("service")
                .required()
                .replaces()
                .one_of(&["mail", "files"])
                .describe("`mail` or `files`."),
        )
        .attribute(bytes("How many bytes. What is there already stays; more is refused.").required())
    }

    fn defaults(&self, _key: &[String]) -> Json {
        json!({ "bytes": null })
    }

    async fn read(&self, api: &Api<'_>, key: &[String]) -> Answer<Option<Json>> {
        let view = api.get(&["accounts", &key[0], &key[1]]).await?;
        Ok(view.filter(|view| !view["quota"].is_null()).map(|view| member("bytes", view["quota"].clone())))
    }

    async fn write(&self, api: &Api<'_>, key: &[String], rule: &Json) -> Answer<()> {
        api.put(&["accounts", &key[0], &key[1], "quota"], Some(rule)).await.map(drop)
    }
}

pub struct Module;

impl Rule for Module {
    const KEYS: &'static [&'static str] = &["module"];
    const IDENTITY: &'static [&'static str] = &["tenant", "module"];
    const NAMES: &'static [&'static str] = &["enabled"];
    const WORDS: &'static [(&'static str, &'static str)] = &[("", "module")];

    fn schema(&self) -> Schema {
        Schema::new(
            "Whether a tenant uses one of kernoid's modules, such as `jitsi` or `clamav`. The configuration of the \
             server says which there are. Destroying it switches the module off for the tenant, kernoid's default.",
        )
        .attribute(Attribute::string("module").required().replaces().describe("The name of the module."))
        .attribute(Attribute::bool("enabled").default(true).describe("Whether the tenant uses it."))
    }

    fn defaults(&self, _key: &[String]) -> Json {
        member("enabled", false)
    }

    async fn read(&self, api: &Api<'_>, key: &[String]) -> Answer<Option<Json>> {
        api.find(&["tenant", "modules"], |module| module["name"] == key[0].as_str()).await
    }

    async fn write(&self, api: &Api<'_>, key: &[String], rule: &Json) -> Answer<()> {
        api.put(&["tenant", "modules", &key[0]], Some(rule)).await.map(drop)
    }
}

pub struct Encryption;

impl Rule for Encryption {
    const IDENTITY: &'static [&'static str] = &["tenant"];
    const NAMES: &'static [&'static str] = &["mail", "vaults", "collections", "recovery"];
    const WORDS: &'static [(&'static str, &'static str)] = &[("recovery", "recovery")];

    fn schema(&self) -> Schema {
        let rule = |name: &str, what: &str| {
            Attribute::string(name)
                .default("allowed")
                .one_of(&["allowed", "required", "forbidden"])
                .describe(format!("End-to-end encryption of {what}: `allowed`, `required` or `forbidden`."))
        };
        Schema::new(
            "What the accounts of a tenant may encrypt end to end. `forbidden` does not touch what is encrypted already. \
             There is one for a tenant; destroying it allows everything and requires nothing, kernoid's default.",
        )
        .attribute(rule("mail", "mail"))
        .attribute(rule("vaults", "folders"))
        .attribute(rule("collections", "calendars and address books"))
        .attribute(Attribute::bool("recovery").default(false).describe(
            "Whether the key of every account has to be recoverable with the tenant's recovery key. An administrator \
             makes that key before, in the administration of the web app, which keeps its secret half from kernoid.",
        ))
    }

    fn defaults(&self, _key: &[String]) -> Json {
        json!({ "mail": "allowed", "vaults": "allowed", "collections": "allowed", "recovery": false })
    }

    async fn read(&self, api: &Api<'_>, _key: &[String]) -> Answer<Option<Json>> {
        api.get(&["tenant", "e2e"]).await
    }

    async fn write(&self, api: &Api<'_>, _key: &[String], rule: &Json) -> Answer<()> {
        api.put(&["tenant", "e2e"], Some(rule)).await.map(drop)
    }
}

pub struct OwnRequests;

impl Rule for OwnRequests {
    const IDENTITY: &'static [&'static str] = &["tenant"];
    const NAMES: &'static [&'static str] = &["erasure"];
    const WORDS: &'static [(&'static str, &'static str)] = &[("", "erasure")];

    fn schema(&self) -> Schema {
        Schema::new(
            "What the people of a tenant may ask for themselves about what is kept of them. An export they always may. \
             Requests already made go on. There is one for a tenant; destroying it allows both, kernoid's default.",
        )
        .attribute(Attribute::bool("erasure").required().describe(
            "Whether they may have their account and what it keeps erased. Otherwise they ask an administrator.",
        ))
    }

    fn defaults(&self, _key: &[String]) -> Json {
        member("erasure", true)
    }

    async fn read(&self, api: &Api<'_>, _key: &[String]) -> Answer<Option<Json>> {
        api.get(&["privacy", "own-requests"]).await
    }

    async fn write(&self, api: &Api<'_>, _key: &[String], rule: &Json) -> Answer<()> {
        api.put(&["privacy", "own-requests"], Some(rule)).await.map(drop)
    }
}

pub struct Periods;

const LONGEST: i64 = 3650;

impl Rule for Periods {
    const IDENTITY: &'static [&'static str] = &["tenant"];
    const NAMES: &'static [&'static str] = &[
        "export_due_days",
        "erase_due_days",
        "restrict_due_days",
        "release_due_days",
        "grace_days",
        "link_days",
        "warn_days",
    ];
    const WORDS: &'static [(&'static str, &'static str)] = &[
        ("", "export_due_days"),
        ("", "erase_due_days"),
        ("", "restrict_due_days"),
        ("", "release_due_days"),
        ("", "link_days"),
        ("", "warn_days"),
        ("", "grace_days"),
    ];

    fn schema(&self) -> Schema {
        let due = |name: &str, what: &str| {
            Attribute::number(name)
                .check(whole(1, LONGEST))
                .describe(format!("Within how many days {what} is to be done. Without it there is no due date."))
        };
        Schema::new(
            "The periods of requests about what is kept of a person. They count for what is asked from now on. There is \
             one for a tenant; destroying it sets kernoid's defaults.",
        )
        .attribute(due("export_due_days", "an export"))
        .attribute(due("erase_due_days", "an erasure"))
        .attribute(due("restrict_due_days", "a restriction"))
        .attribute(due("release_due_days", "the end of a restriction"))
        .attribute(
            Attribute::number("grace_days")
                .default(14)
                .check(whole(0, LONGEST))
                .describe("How many days an erasure can be withdrawn. With 0 it begins at once."),
        )
        .attribute(
            Attribute::number("link_days")
                .default(7)
                .check(whole(1, LONGEST))
                .describe("How many days the archive of an export can be fetched."),
        )
        .attribute(
            Attribute::number("warn_days")
                .default(3)
                .check(whole(0, LONGEST))
                .describe("How many days before its due date a request counts as due soon."),
        )
    }

    fn defaults(&self, _key: &[String]) -> Json {
        json!({
            "export_due_days": null, "erase_due_days": null, "restrict_due_days": null, "release_due_days": null,
            "grace_days": 14, "link_days": 7, "warn_days": 3,
        })
    }

    async fn read(&self, api: &Api<'_>, _key: &[String]) -> Answer<Option<Json>> {
        api.get(&["privacy", "periods"]).await
    }

    async fn write(&self, api: &Api<'_>, _key: &[String], rule: &Json) -> Answer<()> {
        api.put(&["privacy", "periods"], Some(rule)).await.map(drop)
    }
}

pub struct CredentialIssuer;

impl Rule for CredentialIssuer {
    const IDENTITY: &'static [&'static str] = &["tenant"];
    const NAMES: &'static [&'static str] = &["wallet_attestation", "attesters"];
    const WORDS: &'static [(&'static str, &'static str)] =
        &[("wallet_attestation", "wallet_attestation"), ("", "attesters")];

    fn schema(&self) -> Schema {
        Schema::new(
            "Which wallets a tenant issues digital credentials to. There is one for a tenant; destroying it takes every \
             wallet, kernoid's default.",
        )
        .attribute(
            Attribute::string("wallet_attestation")
                .required()
                .one_of(&["off", "optional", "required"])
                .describe("Whether a wallet has to show an attestation of its provider: `off`, `optional`, `required`."),
        )
        .attribute(
            Attribute::new("attesters", Type::list(Type::String))
                .default(Vec::<String>::new())
                .check(common::each(common::is_certificate))
                .describe("The certification authorities of the wallet providers whose attestations count, each as PEM."),
        )
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        let required = matches!(config.value("wallet_attestation"), Value::String(text) if text == "required");
        if required && !is_set(config, "attesters") {
            let detail = "Without the authorities of wallet providers no wallet could show an attestation that counts.";
            found.push(Diagnostic::error("Missing authorities", detail).at(Path::attribute("attesters")));
        }
    }

    fn defaults(&self, _key: &[String]) -> Json {
        json!({ "wallet_attestation": "off", "attesters": [] })
    }

    async fn read(&self, api: &Api<'_>, _key: &[String]) -> Answer<Option<Json>> {
        api.get(&["credentials", "issuer"]).await
    }

    async fn write(&self, api: &Api<'_>, _key: &[String], rule: &Json) -> Answer<()> {
        api.put(&["credentials", "issuer"], Some(rule)).await.map(drop)
    }

    fn fill(&self, attributes: &mut Object, rule: &Json) {
        common::fill(attributes, rule, &["wallet_attestation"]);
        common::fill_certificates(attributes, "attesters", &rule["attesters"]);
    }
}
