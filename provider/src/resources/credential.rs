// SPDX-License-Identifier: MIT
//! Digital credentials in wallets: which of others count, what a tenant asks for, and what it issues itself.

use kernoid_tofu::{
    Attribute, Change, Context, Diagnostic, Import, Nesting, Object, Path, Plan, Resource, Result, Schema, State, Type,
    Value,
};
use serde_json::{Value as Json, json};

use crate::{
    client::{Api, Client, instance, tenant},
    common::{
        self, body, each, fill, fill_certificates, id, import, import_of_instance, is_certificate, is_id, is_set, name,
        plan_tenant, whole,
    },
};

/// Settings kernoid keeps under an id, writes as a whole and tells in a list alone.
pub trait Settings: Send + Sync + 'static {
    const PATH: &'static [&'static str];
    const OF_INSTANCE: bool = false;
    const NAMES: &'static [&'static str];
    const WORDS: &'static [(&'static str, &'static str)];
    /// Its schema, but for the tenant and the id.
    fn schema(&self) -> Schema;
    fn validate(&self, _config: &Object, _found: &mut Vec<Diagnostic>) {}
    fn write(&self, planned: &Object) -> Json {
        body(planned, Self::NAMES)
    }
    /// What the server has, in the words of the state where they mean the same.
    fn read(&self, attributes: &mut Object, there: &Json) {
        fill(attributes, there, Self::NAMES);
    }
}

pub struct Listed<S>(pub S);

impl<S: Settings> Listed<S> {
    async fn api<'a>(cx: &'a Context<Client>, attributes: &Object) -> Result<Api<'a>> {
        if S::OF_INSTANCE { instance(cx) } else { tenant(cx, attributes).await }
    }
}

impl<S: Settings> Resource for Listed<S> {
    type Client = Client;

    fn schema(&self) -> Schema {
        let schema = self.0.schema().attribute(id());
        if S::OF_INSTANCE { schema } else { schema.attribute(common::tenant()) }
    }

    fn identity(&self) -> &'static [&'static str] {
        if S::OF_INSTANCE { &["id"] } else { &["tenant", "id"] }
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        self.0.validate(config, found);
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        if S::OF_INSTANCE { Ok(()) } else { plan_tenant(cx, plan).await }
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = Self::api(cx, &change.planned).await?;
        let made = api.post(S::PATH, &self.0.write(&change.planned)).await;
        let id = Api::id(&made.map_err(|failure| failure.among(S::WORDS))?)?;
        let mut state = change.into_state();
        if !S::OF_INSTANCE {
            state.attributes.set("tenant", api.tenant);
        }
        state.attributes.set("id", id);
        Ok(state)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = Self::api(cx, &state.attributes).await?;
        let id: String = state.attributes.get("id")?;
        let Some(there) = api.find(S::PATH, |there| there["id"] == id.as_str()).await? else { return Ok(None) };
        if !S::OF_INSTANCE {
            state.attributes.set("tenant", api.tenant);
        }
        self.0.read(&mut state.attributes, &there);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = Self::api(cx, &change.planned).await?;
        let id: String = change.planned.get("id")?;
        let done = api.put(&[S::PATH, &[&id]].concat(), Some(&self.0.write(&change.planned))).await;
        done.map_err(|failure| failure.among(S::WORDS))?;
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = Self::api(cx, &state.attributes).await?;
        Ok(api.delete(&[S::PATH, &[&state.attributes.get::<String>("id")?]].concat(), &[]).await?)
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        if S::OF_INSTANCE { import_of_instance(of, &["id"]) } else { import(of, &["id"]) }
    }
}

const FORMATS: &[&str] = &["dc+sd-jwt", "mso_mdoc"];

pub struct Trust;

impl Settings for Trust {
    const PATH: &'static [&'static str] = &["credentials", "trust"];
    const OF_INSTANCE: bool = true;
    const NAMES: &'static [&'static str] =
        &["name", "format", "credential_type", "anchors", "subject_claims", "trusted_list"];
    const WORDS: &'static [(&'static str, &'static str)] = &[
        ("subject claim", "subject_claims"),
        ("trusted list", "trusted_list"),
        ("anchor", "anchors"),
        ("format", "format"),
        ("credential type", "credential_type"),
        ("name", "name"),
    ];

    fn schema(&self) -> Schema {
        Schema::new(
            "Which digital credentials of others the instance takes from wallets: of what type, and from issuers under \
             which authorities. A `kernoid_credential_purpose` says what they are asked for. One that purposes take is \
             not removed. The login needs `instance.manage`.",
        )
        .attribute(name("What it is called.").required())
        .attribute(
            Attribute::string("format")
                .required()
                .one_of(FORMATS)
                .describe("The format of the credentials: `dc+sd-jwt` or `mso_mdoc`."),
        )
        .attribute(
            Attribute::string("credential_type")
                .required()
                .describe("Their type: the `vct` of an SD-JWT VC, or the document type of an mdoc."),
        )
        .attribute(
            Attribute::new("anchors", Type::list(Type::String))
                .default(Vec::<String>::new())
                .check(each(is_certificate))
                .describe("The certificates of the authorities whose issuers count, each as PEM."),
        )
        .attribute(
            Attribute::new("subject_claims", Type::list(Type::list(Type::String)))
                .default(Vec::<Value>::new())
                .describe(
                    "The claims that together say who somebody is, each as its path; an account is linked by them. \
                     Needed to log in with these credentials.",
                ),
        )
        .attribute(
            Attribute::nested(
                "trusted_list",
                Nesting::Single,
                vec![
                    Attribute::string("url").required().describe("Its address, with `https`."),
                    Attribute::new("signers", Type::list(Type::String))
                        .required()
                        .check(each(is_certificate))
                        .describe("The certificates it may be signed with, each as PEM."),
                    Attribute::bool("list_of_lists").default(false).describe("Whether it is a list of further lists."),
                    Attribute::new("territories", Type::list(Type::String))
                        .default(Vec::<String>::new())
                        .describe("Of a list of lists: the territories whose lists are read. Without any: all."),
                    Attribute::new("service_types", Type::list(Type::String))
                        .default(Vec::<String>::new())
                        .describe("The types of services that count. Without any: all."),
                ],
            )
            .describe("A signed list of authorities kernoid reads again and again, beside or instead of `anchors`."),
        )
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        if !is_set(config, "anchors") && !is_set(config, "trusted_list") {
            let detail = "Set \"anchors\", \"trusted_list\" or both.";
            found.push(Diagnostic::error("Nothing to trust", detail).at(Path::attribute("anchors")));
        }
    }

    fn read(&self, attributes: &mut Object, there: &Json) {
        fill(attributes, there, &["name", "format", "credential_type"]);
        fill_certificates(attributes, "anchors", &there["anchors"]);
        // What is empty the server leaves out.
        attributes.set("subject_claims", common::value(&or_empty(&there["subject_claims"])));
        let list = &there["trusted_list"];
        attributes.set("trusted_list", if list.is_null() { Value::Null } else { trusted_list(list) });
    }
}

fn or_empty(list: &Json) -> Json {
    if list.is_null() { json!([]) } else { list.clone() }
}

fn trusted_list(list: &Json) -> Value {
    common::value(&json!({
        "url": list["url"],
        "signers": list["signers"],
        "list_of_lists": list["list_of_lists"] == true,
        "territories": or_empty(&list["territories"]),
        "service_types": or_empty(&list["service_types"]),
    }))
}

pub struct Purpose;

/// JSON in an attribute: what it says counts, not how it is written.
fn json_text(name: &str) -> Attribute {
    Attribute::string(name).check(|value| match value {
        Value::String(text) if parse(text).is_object() => Ok(()),
        _ => Err("must be a JSON object, best from jsonencode()".into()),
    })
}

fn parse(text: &str) -> Json {
    serde_json::from_str(text).unwrap_or_default()
}

fn fill_json(attributes: &mut Object, name: &str, there: &Json) {
    if matches!(attributes.value(name), Value::String(text) if parse(text) == *there) {
        return;
    }
    attributes.set(name, (!there.is_null()).then(|| there.to_string()));
}

impl Settings for Purpose {
    const PATH: &'static [&'static str] = &["credentials", "purposes"];
    const NAMES: &'static [&'static str] = &["name", "use", "trust", "registration_certificate"];
    const WORDS: &'static [(&'static str, &'static str)] = &[
        ("registration certificate", "registration_certificate"),
        ("dataset", "registrar_dataset"),
        ("trust configuration", "trust"),
        ("query", "query"),
        ("login", "query"),
        ("name", "name"),
    ];

    fn schema(&self) -> Schema {
        Schema::new(
            "What a tenant asks wallets for: to log in with a credential, or to check something. The login needs \
             `identity_providers.manage`.",
        )
        .attribute(name("What people see that it is for.").required())
        .attribute(
            Attribute::string("use")
                .required()
                .one_of(&["login", "check"])
                .describe("`login`, or `check` – a program asks and gets the claims."),
        )
        .attribute(
            json_text("query")
                .required()
                .describe("Which credentials and claims are asked for: a DCQL query (OpenID4VP, 6), as JSON."),
        )
        .attribute(
            Attribute::new("trust", Type::set(Type::String))
                .required()
                .check(each(|id| match id {
                    Value::String(id) if is_id(id) => Ok(()),
                    _ => Err("is no id".into()),
                }))
                .describe("The ids of the `kernoid_credential_trust` whose credentials it takes."),
        )
        .attribute(
            Attribute::string("registration_certificate")
                .describe("The registration certificate wallets are shown, if the tenant has one."),
        )
        .attribute(
            json_text("registrar_dataset").describe("What is registered about the tenant, as JSON, if anything."),
        )
    }

    fn write(&self, planned: &Object) -> Json {
        let mut purpose = body(planned, Self::NAMES);
        for name in ["query", "registrar_dataset"] {
            if let Value::String(text) = planned.value(name) {
                purpose[name] = parse(text);
            }
        }
        purpose
    }

    fn read(&self, attributes: &mut Object, there: &Json) {
        fill(attributes, there, Self::NAMES);
        for name in ["query", "registrar_dataset"] {
            fill_json(attributes, name, &there[name]);
        }
    }
}

pub struct CredentialType;

impl Settings for CredentialType {
    const PATH: &'static [&'static str] = &["credentials", "types"];
    const NAMES: &'static [&'static str] = &["name", "title", "claims", "formats", "lifetime_secs", "approval"];
    const WORDS: &'static [(&'static str, &'static str)] = &[
        ("lifetime", "lifetime_secs"),
        ("title", "title"),
        ("claims", "claims"),
        ("formats", "formats"),
        ("name", "name"),
        ("", "name"),
    ];

    fn schema(&self) -> Schema {
        Schema::new(
            "A digital credential a tenant issues to the wallets of its people, such as an employee's card. What wallets \
             have stays valid until it ends, also when the type is destroyed. `kernoid_credential_issuer` says which \
             wallets get any. The login needs `identity_providers.manage`.",
        )
        .attribute(
            Attribute::string("name")
                .required()
                .replaces()
                .check(|value| match value {
                    Value::String(name)
                        if (1..=64).contains(&name.len())
                            && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') =>
                    {
                        Ok(())
                    }
                    _ => Err("must have 1 to 64 lowercase letters, digits and dashes".into()),
                })
                .describe("Its name in addresses, such as `employee`."),
        )
        .attribute(Attribute::string("title").required().check(common::is_name).describe("What wallets show."))
        .attribute(
            Attribute::new("claims", Type::set(Type::String))
                .required()
                .describe("What it says of a person: some of `tenant`, `name`, `email`, `roles`."),
        )
        .attribute(
            Attribute::new("formats", Type::set(Type::String))
                .required()
                .describe("The formats it is issued in: `dc+sd-jwt`, `mso_mdoc`."),
        )
        .attribute(
            Attribute::number("lifetime_secs")
                .required()
                .check(whole(60, 366 * 24 * 3600))
                .describe("How many seconds one is valid: from a minute to a year."),
        )
        .attribute(
            Attribute::bool("approval").default(false).describe("Whether an administrator approves each request first."),
        )
    }

    fn read(&self, attributes: &mut Object, there: &Json) {
        fill(attributes, there, Self::NAMES);
        attributes.set("approval", there["approval"] == true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_that_says_the_same_is_no_change() {
        let mut attributes = Object::new().with("query", "{ \"b\": 1, \"a\": [2] }");
        fill_json(&mut attributes, "query", &json!({ "a": [2], "b": 1 }));
        assert_eq!(*attributes.value("query"), Value::from("{ \"b\": 1, \"a\": [2] }"));
        fill_json(&mut attributes, "query", &json!({ "a": [3] }));
        assert_eq!(*attributes.value("query"), Value::from("{\"a\":[3]}"));
        fill_json(&mut attributes, "query", &Json::Null);
        assert!(attributes.value("query").is_null());
    }
}
