// SPDX-License-Identifier: MIT
//! Things that are there or not, under a key the configuration chooses – a limit, a rule of retention, a share.

use kernoid_tofu::{Change, Context, Diagnostic, Import, Object, Plan, Resource, Result, Schema, State};
use serde_json::Value as Json;

use super::group::exists;
use crate::{
    client::{Answer, Api, Client, instance, tenant},
    common::{self, fill, import, plan_tenant},
};

/// What they differ in.
pub trait Entry: Send + Sync + 'static {
    /// What it is, in the error that it is there already.
    const WHAT: &'static str;
    /// Whether it is the instance's and belongs to no tenant.
    const OF_INSTANCE: bool = false;
    /// The attributes that name it.
    const KEYS: &'static [&'static str];
    /// The attribute, if there is one, that says which part of the whole it is about. It may be left out, and stands
    /// behind a `#` in an id to import.
    const PART: Option<&'static str> = None;
    /// The keys and the part, with the tenant before them unless it is the instance's.
    const IDENTITY: &'static [&'static str];
    /// What can change, by the names the API has for it.
    const NAMES: &'static [&'static str];
    /// Words of a refusal, or its members, and the attributes they are about.
    const WORDS: &'static [(&'static str, &'static str)];
    /// Its schema, but for the tenant.
    fn schema(&self) -> Schema;
    /// What goes with what.
    fn validate(&self, _config: &Object, _found: &mut Vec<Diagnostic>) {}
    /// What there is under the key of `attributes`, if anything.
    fn read(&self, api: &Api<'_>, attributes: &Object) -> impl Future<Output = Result<Option<Json>>> + Send;
    fn write(&self, api: &Api<'_>, attributes: &Object) -> impl Future<Output = Result<Answer<()>>> + Send;
    fn remove(&self, api: &Api<'_>, attributes: &Object) -> impl Future<Output = Result<Answer<()>>> + Send;
}

/// An entry as a resource.
pub struct Keyed<E>(pub E);

impl<E: Entry> Keyed<E> {
    async fn api<'a>(cx: &'a Context<Client>, attributes: &Object) -> Result<Api<'a>> {
        if E::OF_INSTANCE { instance(cx) } else { tenant(cx, attributes).await }
    }

    async fn write(&self, api: &Api<'_>, change: Change) -> Result<State> {
        self.0.write(api, &change.planned).await?.map_err(|failure| failure.among(E::WORDS))?;
        let mut state = change.into_state();
        if !E::OF_INSTANCE {
            state.attributes.set("tenant", api.tenant.clone());
        }
        Ok(state)
    }
}

impl<E: Entry> Resource for Keyed<E> {
    type Client = Client;

    fn schema(&self) -> Schema {
        if E::OF_INSTANCE { self.0.schema() } else { self.0.schema().attribute(common::tenant()) }
    }

    fn identity(&self) -> &'static [&'static str] {
        E::IDENTITY
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        self.0.validate(config, found);
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        if E::OF_INSTANCE { Ok(()) } else { plan_tenant(cx, plan).await }
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = Self::api(cx, &change.planned).await?;
        if self.0.read(&api, &change.planned).await?.is_some() {
            let keys = E::KEYS.iter().map(|key| Ok(change.planned.get::<String>(key)?)).collect::<Result<Vec<_>>>()?;
            return Err(exists(E::WHAT, E::KEYS[E::KEYS.len() - 1], &keys.join("/")));
        }
        self.write(&api, change).await
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = Self::api(cx, &state.attributes).await?;
        let Some(there) = self.0.read(&api, &state.attributes).await? else { return Ok(None) };
        if !E::OF_INSTANCE {
            state.attributes.set("tenant", api.tenant);
        }
        fill(&mut state.attributes, &there, E::NAMES);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = Self::api(cx, &change.planned).await?;
        self.write(&api, change).await
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = Self::api(cx, &state.attributes).await?;
        Ok(self.0.remove(&api, &state.attributes).await?.or_else(|failure| failure.unless_gone())?)
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        let whole = |of| if E::OF_INSTANCE { common::import_of_instance(of, E::KEYS) } else { import(of, E::KEYS) };
        let (Some(part), Import::Id(id)) = (E::PART, &of) else { return whole(of) };
        let (id, of_it) = id.split_once('#').map_or((id.as_str(), None), |(id, part)| (id, Some(part.to_owned())));
        let mut state = whole(Import::Id(id.to_owned()))?;
        state.attributes.set(part, of_it);
        Ok(state)
    }
}
