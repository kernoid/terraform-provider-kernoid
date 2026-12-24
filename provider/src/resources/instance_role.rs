// SPDX-License-Identifier: MIT
//! What is the instance's: its roles, who has them, and its further hosts.

use kernoid_tofu::{Attribute, Error, Object, Result, Schema, Type, Value};
use serde_json::{Value as Json, json};

use super::{
    entry::Entry,
    group::{keys, texts},
};
use crate::{
    client::{Answer, Api},
    common::{body, is_domain, principal, principal_kind},
};

pub struct Role;

impl Role {
    fn path(attributes: &Object) -> Result<String> {
        Ok(attributes.get::<String>("name")?)
    }
}

impl Entry for Role {
    const WHAT: &'static str = "An instance role with this name";
    const OF_INSTANCE: bool = true;
    const KEYS: &'static [&'static str] = &["name"];
    const IDENTITY: &'static [&'static str] = &["name"];
    const NAMES: &'static [&'static str] = &["permissions"];
    const WORDS: &'static [(&'static str, &'static str)] = &[("permission", "permissions"), ("", "name")];

    fn schema(&self) -> Schema {
        Schema::new(
            "A role of the instance: a name for permissions over all its tenants, given with \
             `kernoid_instance_role_assignment`. kernoid's own, `instance_admin` and `instance_auditor`, are there \
             without a resource. One that somebody has is not removed. The login needs `instance_roles.manage`.",
        )
        .attribute(
            Attribute::string("name")
                .required()
                .replaces()
                .check(|value| match value {
                    Value::String(name) if !name.is_empty() && !name.contains(['/', ' ']) => Ok(()),
                    _ => Err("must be a name without spaces and slashes".into()),
                })
                .describe("Its name."),
        )
        .attribute(
            Attribute::new("permissions", Type::set(Type::String))
                .required()
                .describe("What it allows, such as `instance.read`; the login must have each of them itself."),
        )
    }

    async fn read(&self, api: &Api<'_>, attributes: &Object) -> Result<Option<Json>> {
        let role = api.get(&["instance", "roles", &Self::path(attributes)?]).await?;
        if role.as_ref().is_some_and(|role| role["builtin"] == true) {
            return Err(Error::new("A role of kernoid's own", "It is there in every instance and cannot be managed."));
        }
        Ok(role)
    }

    async fn write(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        let role = body(attributes, &["permissions"]);
        Ok(api.put(&["instance", "roles", &Self::path(attributes)?], Some(&role)).await.map(drop))
    }

    async fn remove(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        Ok(api.delete(&["instance", "roles", &Self::path(attributes)?], &[]).await)
    }
}

pub struct RoleAssignment;

const ASSIGNMENT: &[&str] = &["role", "principal_kind", "principal"];

impl Entry for RoleAssignment {
    const WHAT: &'static str = "The assignment";
    const OF_INSTANCE: bool = true;
    const KEYS: &'static [&'static str] = ASSIGNMENT;
    const IDENTITY: &'static [&'static str] = ASSIGNMENT;
    const NAMES: &'static [&'static str] = &[];
    const WORDS: &'static [(&'static str, &'static str)] = &[("role", "role"), ("", "principal")];

    fn schema(&self) -> Schema {
        Schema::new(
            "An instance role for an account or a group of any tenant of the instance. kernoid does not take the last \
             `instance_admin` from anybody. The login needs `instance_roles.manage`.",
        )
        .attribute(
            Attribute::string("role").required().replaces().describe(
                "The name of the role: of a `kernoid_instance_role`, or `instance_admin` or `instance_auditor`.",
            ),
        )
        .attribute(principal_kind())
        .attribute(principal())
    }

    async fn read(&self, api: &Api<'_>, attributes: &Object) -> Result<Option<Json>> {
        let [role, kind, principal] = keys(attributes, ASSIGNMENT)?;
        Ok(api.get(&["instance", "roles", &role, &kind, &principal]).await?)
    }

    async fn write(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        let [role, kind, principal] = keys(attributes, ASSIGNMENT)?;
        Ok(api.put(&["instance", "roles", &role, &kind, &principal], None).await.map(drop))
    }

    async fn remove(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        let [role, kind, principal] = keys(attributes, ASSIGNMENT)?;
        Ok(api.delete(&["instance", "roles", &role, &kind, &principal], &[]).await)
    }
}

pub struct Domain;

impl Entry for Domain {
    const WHAT: &'static str = "The host";
    const OF_INSTANCE: bool = true;
    const KEYS: &'static [&'static str] = &["domain"];
    const IDENTITY: &'static [&'static str] = &["domain"];
    const NAMES: &'static [&'static str] = &[];
    const WORDS: &'static [(&'static str, &'static str)] = &[("", "domain")];

    fn schema(&self) -> Schema {
        Schema::new(
            "A further host the instance answers to, besides its main one. That host's DNS and its certificate are the \
             server's matter. The login needs `instance.manage`.",
        )
        .attribute(
            Attribute::string("domain")
                .required()
                .replaces()
                .check(is_domain)
                .describe("The host, such as `login.example.org`."),
        )
    }

    async fn read(&self, api: &Api<'_>, attributes: &Object) -> Result<Option<Json>> {
        let domain: String = attributes.get("domain")?;
        let details = api.get(&["instance", "details"]).await?.unwrap_or_default();
        if details["primary_domain"] == domain.as_str() {
            return Err(Error::new("The main host", "The main host of the instance is no further one."));
        }
        Ok(texts(&details["domains"]).any(|there| there == domain).then(|| json!({})))
    }

    async fn write(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        Ok(api.put(&["instance", "domains", &attributes.get::<String>("domain")?], None).await.map(drop))
    }

    async fn remove(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        Ok(api.delete(&["instance", "domains", &attributes.get::<String>("domain")?], &[]).await)
    }
}
