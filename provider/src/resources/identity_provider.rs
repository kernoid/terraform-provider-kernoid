// SPDX-License-Identifier: MIT
//! Identity providers of others that people log in with.

use std::collections::BTreeSet;

use kernoid_codec::{base64, x509::pem};
use kernoid_http::Url;
use kernoid_tofu::{
    Attribute, Change, Context, Diagnostic, Import, Nesting, Object, Path, Plan, Resource, Result, Schema, State, Type,
    Value,
};
use serde_json::{Value as Json, json};

use super::group::texts;
use crate::{
    client::{Api, Client, tenant},
    common::{self, Secret, body, changes, differs, each, fill, id, import, is_domain, is_set, name, plan_tenant},
};

pub struct IdentityProvider;

const SECRET: Secret<'_> = Secret { name: "client_secret", version: "client_secret_version" };
/// What the API calls the same, but for `issuer`, `client_id` and `saml`.
const PLAIN: &[&str] = &["name", "scopes", "domains", "auto_create", "auto_link", "sync_profile", "register"];
const WORDS: &[(&str, &str)] = &[
    ("certificate", "saml"),
    ("sso url", "saml"),
    ("slo url", "saml"),
    ("saml", "saml"),
    ("attribute name", "saml"),
    ("scope", "scopes"),
    ("domain", "domains"),
    ("identity provider already", "domains"),
    ("client id", "client_id"),
    ("name has", "name"),
    ("", "issuer"),
];

fn flag(name: &str, description: &str) -> Attribute {
    Attribute::bool(name).default(false).describe(description)
}

impl Resource for IdentityProvider {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "A provider of others that people of the tenant log in with: OpenID Connect, or SAML 2.0 with `saml`. \
             `redirect_uri` is what to register there. One that accounts are linked with is not removed.",
        )
        .attribute(common::tenant())
        .attribute(name("What the button of the login page says.").required())
        .attribute(
            Attribute::string("issuer")
                .required()
                .describe("The issuer's address, or with SAML the entity id of the provider."),
        )
        .attribute(
            Attribute::string("client_id").describe("The client id the provider gave. Needed unless `saml` is set."),
        )
        .attribute(
            Attribute::string("client_secret")
                .write_only()
                .sensitive()
                .describe("The secret that goes with it. Without one kernoid logs in to the provider with PKCE alone."),
        )
        .attribute(common::version_of("client_secret"))
        .attribute(
            Attribute::new("scopes", Type::set(Type::String))
                .optional_computed()
                .check(|scopes| match scopes {
                    Value::List(scopes)
                        if scopes.is_empty()
                            || scopes.iter().any(|scope| scope.is_unknown() || *scope == Value::from("openid")) =>
                    {
                        Ok(())
                    }
                    _ => Err("must have \"openid\" among them".into()),
                })
                .describe("What kernoid asks the provider for. By default `openid`, `email` and `profile`."),
        )
        .attribute(
            Attribute::new("domains", Type::set(Type::String))
                .default(Vec::<String>::new())
                .check(each(is_domain))
                .describe(
                    "Whoever enters an address on one of these is sent to the provider. They are verified domains.",
                ),
        )
        .attribute(flag("auto_create", "Whether someone unknown gets an account at the first login."))
        .attribute(flag("auto_link", "Whether a login belongs to the account with the same verified address."))
        .attribute(flag("sync_profile", "Whether the name is taken over at every login."))
        .attribute(flag("register", "Whether people may register with it, if the tenant allows that."))
        .attribute(Attribute::bool("active").default(true).describe("Whether one can log in with it."))
        .attribute(
            flag("instance_wide", "Whether all tenants of the instance use it. The login needs `instance.manage`.")
                .replaces(),
        )
        .attribute(
            Attribute::nested(
                "saml",
                Nesting::Single,
                vec![
                    Attribute::string("sso_url").required().describe("Where people are sent to log in."),
                    Attribute::new("certificates", Type::set(Type::String))
                        .required()
                        .describe("The certificates the provider signs with, as PEM or as Base64 of the DER."),
                    Attribute::string("email_attribute").describe("The attribute with the email address."),
                    Attribute::string("name_attribute").describe("The attribute with the person's name."),
                    flag("sign_requests", "Whether kernoid signs its requests."),
                    Attribute::string("slo_url").describe("Where logouts are sent."),
                ],
            )
            .describe("Set for a SAML 2.0 provider."),
        )
        .attribute(
            Attribute::string("redirect_uri")
                .computed()
                .keeps()
                .describe("What to register at the provider: the redirect URI, or the ACS URL of SAML."),
        )
        .attribute(
            Attribute::string("sp_entity_id")
                .computed()
                .keeps()
                .describe("With SAML: kernoid's own entity id, which is where its metadata is."),
        )
        .attribute(id())
    }

    fn identity(&self) -> &'static [&'static str] {
        &["tenant", "id"]
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        SECRET.validate(config, found);
        if config.value("saml").is_null() {
            if !is_set(config, "client_id") {
                let detail = "An OpenID Connect provider needs the client id it gave. For SAML, set \"saml\".";
                found.push(Diagnostic::error("Missing client id", detail).at(Path::attribute("client_id")));
            }
            return;
        }
        for name in ["client_id", "client_secret", "scopes"] {
            if !config.value(name).is_null() && !config.value("saml").is_unknown() {
                let detail = format!("The attribute \"{name}\" belongs to OpenID Connect, not to SAML.");
                found.push(Diagnostic::error("Not with SAML", detail).at(Path::attribute(name)));
            }
        }
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await?;
        let saml = plan.planned.value("saml").clone();
        if plan.config.value("scopes").is_null() && !saml.is_unknown() {
            let scopes: &[&str] = if saml.is_null() { &["email", "openid", "profile"] } else { &[] };
            plan.planned.set("scopes", scopes.to_vec());
        }
        if saml.is_null() {
            plan.planned.set("sp_entity_id", Value::Null);
        }
        // OpenID Connect does not become SAML; and what is registered at the provider depends on which it is.
        if let Some(prior) = &plan.prior
            && prior.value("saml").is_null() != saml.is_null()
        {
            plan.replaces.push(Path::attribute("saml"));
        }
        Ok(())
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let planned = &change.planned;
        let mut new = body(planned, &[PLAIN, &["issuer", "instance_wide"]].concat());
        new["client_id"] = planned.get::<Option<String>>("client_id")?.unwrap_or_default().into();
        new["client_secret"] = json!(change.config.get::<Option<String>>("client_secret")?);
        new["saml"] = saml(planned);
        let made = api.post(&["identity-providers"], &new).await;
        let made = made.map_err(|failure| failure.about(planned, &["scopes"], WORDS))?;
        let id = Api::id(&made)?;
        let active: bool = planned.get("active")?;
        let mut state = change.into_state();
        state.attributes.set("tenant", api.tenant.clone()).set("id", id.as_str());
        fill(&mut state.attributes, &made, &["redirect_uri", "sp_entity_id"]);
        if !active && let Err(failure) = api.patch(&["identity-providers", &id], json!({ "active": false })).await {
            return Err(failure.at("active").with_state(state));
        }
        Ok(state)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let id: String = state.attributes.get("id")?;
        let Some(view) = api.get(&["identity-providers", &id]).await? else { return Ok(None) };
        let attributes = &mut state.attributes;
        attributes.set("tenant", api.tenant);
        fill(attributes, &view, PLAIN);
        fill(attributes, &view, &["active", "instance_wide", "redirect_uri", "sp_entity_id"]);
        let client_id = view["client_id"].as_str().filter(|id| !id.is_empty()).map(str::to_owned);
        attributes.set("client_id", client_id);
        // kernoid writes some values in another way; what means the same is no change.
        let issuer = attributes.get::<Option<String>>("issuer")?.unwrap_or_default();
        if view["issuer"] != issuer.trim_end_matches('/') {
            attributes.set("issuer", common::value(&view["issuer"]));
        }
        let before: Object = attributes.get::<Option<_>>("saml")?.unwrap_or_default();
        attributes.set("saml", read_saml(&before, &view["saml"]));
        // Someone took the secret away: the next plan sets it again.
        if view["has_secret"] == false && !attributes.value(SECRET.version).is_null() {
            attributes.set(SECRET.version, Value::Null);
        }
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let id: String = change.planned.get("id")?;
        let (prior, planned) = (change.prior.as_ref(), &change.planned);
        let mut body = changes(prior, planned, &[PLAIN, &["issuer", "client_id", "active"]].concat());
        if differs(prior, planned, "saml") {
            body["saml"] = saml(planned);
        }
        if !planned.value("saml").is_null() {
            ["client_id", "scopes"].iter().for_each(|name| drop(body.as_object_mut().map(|body| body.remove(*name))));
        }
        let done = api.patch(&["identity-providers", &id], body).await;
        done.map_err(|failure| failure.about(planned, &["scopes"], WORDS))?;
        if let Some(secret) = SECRET.changed(prior, planned, &change.config)? {
            let path = ["identity-providers", id.as_str(), "secret"];
            let done = match secret {
                Some(secret) => api.put(&path, Some(&json!({ "client_secret": secret }))).await.map(drop),
                None => api.delete(&path, &[]).await,
            };
            done.map_err(|failure| failure.at("client_secret"))?;
        }
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        Ok(api.delete(&["identity-providers", &state.attributes.get::<String>("id")?], &[]).await?)
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, &["id"])
    }
}

fn saml(planned: &Object) -> Json {
    common::json(planned.value("saml"))
}

const SAML: &[&str] = &["sso_url", "certificates", "email_attribute", "name_attribute", "sign_requests", "slo_url"];

/// The SAML settings the server has, in the words of the state where they mean the same.
fn read_saml(before: &Object, view: &Json) -> Option<Object> {
    if view.is_null() {
        return None;
    }
    let mut saml = Object::new();
    fill(&mut saml, view, SAML);
    for name in ["sso_url", "slo_url"] {
        let same = |text: &str| Url::parse(text).is_ok_and(|url| view[name] == url.as_str());
        if matches!(before.value(name), Value::String(text) if same(text)) {
            saml.set(name, before.value(name).clone());
        }
    }
    let certificates = before.get::<Option<Vec<String>>>("certificates").ok().flatten().unwrap_or_default();
    let there: BTreeSet<_> = texts(&view["certificates"]).map(|text| der(&text)).collect();
    if !certificates.is_empty() && certificates.iter().map(|text| der(text)).collect::<BTreeSet<_>>() == there {
        saml.set("certificates", certificates);
    }
    Some(saml)
}

/// The bytes of a certificate, whichever way it is written; its text if it is none.
fn der(text: &str) -> Vec<u8> {
    let plain: String = text.split_whitespace().collect();
    let der = pem::decode(text.as_bytes(), "CERTIFICATE").or_else(|| base64::STANDARD.decode(plain).ok());
    der.unwrap_or_else(|| text.as_bytes().to_vec())
}
