// SPDX-License-Identifier: MIT
//! What a provider implements: [`Provider`], [`Resource`], [`DataSource`] and [`Ephemeral`]. The methods are written as
//! `async fn`; everything that can be derived from the schema – plans, defaults, checks, replacing – the engine does.

use std::{
    any::type_name,
    collections::BTreeMap,
    fmt,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    time::SystemTime,
};

use serde_json::Value as Json;
use tokio::sync::watch;

use crate::{
    diagnostics::{Diagnostic, Error},
    plan::Plan,
    schema::Schema,
    value::Object,
};

pub type Result<T> = std::result::Result<T, Error>;

/// A provider: its configuration and the client made from it.
pub trait Provider: Send + Sync + 'static {
    /// What the resources work with – a client with its login.
    type Client: Send + Sync + 'static;

    fn schema(&self) -> Schema;

    /// Rules across attributes. Values may be unknown.
    fn validate(&self, _config: &Object, _found: &mut Vec<Diagnostic>) {}

    /// Makes the client. Called only with a configuration that is wholly known; until then
    /// [`Context::client`] says why there is none, and new resources can be planned without.
    fn configure(&self, cx: &Context<()>, config: Object) -> impl Future<Output = Result<Self::Client>> + Send;
}

/// A resource OpenTofu manages.
pub trait Resource: Send + Sync + 'static {
    type Client: Send + Sync + 'static;

    fn schema(&self) -> Schema;

    /// The attributes that tell one object of this type from every other, for as long as it exists. Each has the same
    /// name in the schema; the engine takes the values from the state.
    fn identity(&self) -> &'static [&'static str] {
        &[]
    }

    /// Rules across attributes; those of one are [`Attribute::check`](crate::Attribute::check). Values may be unknown.
    fn validate(&self, _config: &Object, _found: &mut Vec<Diagnostic>) {}

    /// Adjusts a plan the engine made from the schema. Not called when the resource is deleted. There may be no client
    /// yet ([`Context::client`]).
    fn plan(&self, _cx: &Context<Self::Client>, _plan: &mut Plan) -> impl Future<Output = Result<()>> + Send {
        async { Ok(()) }
    }

    /// Makes the object. If that worked and something after it failed: [`Error::with_state`].
    fn create(&self, cx: &Context<Self::Client>, change: Change) -> impl Future<Output = Result<State>> + Send;

    /// The object as it is now; none if it is gone.
    fn read(&self, cx: &Context<Self::Client>, state: State) -> impl Future<Output = Result<Option<State>>> + Send;

    fn update(&self, cx: &Context<Self::Client>, change: Change) -> impl Future<Output = Result<State>> + Send;

    /// Removes the object; that it is gone already is a success.
    fn delete(&self, cx: &Context<Self::Client>, state: State) -> impl Future<Output = Result<()>> + Send;

    /// What [`Resource::read`] needs to find an existing object; `read` follows and fills in the rest.
    fn import(&self, _cx: &Context<Self::Client>, _of: Import) -> impl Future<Output = Result<State>> + Send {
        async { Err(Error::new("Import not supported", "Objects of this type cannot be imported.")) }
    }

    /// Converts a state saved by an older version of the schema to the current one – its shape, not its meaning.
    fn upgrade(&self, version: i64, _state: Json) -> Result<Json> {
        let detail = format!("The state has version {version} of the schema, which this provider cannot convert.");
        Err(Error::new("State of an unknown version", detail))
    }

    /// Takes over the state of a resource of another type (a `moved` block), from this provider or another. None if
    /// objects of that type do not become this one.
    fn take_over(&self, _from: Moved) -> Option<Result<State>> {
        None
    }
}

/// Something read, not managed.
pub trait DataSource: Send + Sync + 'static {
    type Client: Send + Sync + 'static;

    fn schema(&self) -> Schema;

    fn validate(&self, _config: &Object, _found: &mut Vec<Diagnostic>) {}

    /// The configuration with the computed attributes filled in.
    fn read(&self, cx: &Context<Self::Client>, config: Object) -> impl Future<Output = Result<Object>> + Send;
}

/// Something that exists for one run and is in no plan or state – short-lived logins, secrets.
pub trait Ephemeral: Send + Sync + 'static {
    type Client: Send + Sync + 'static;

    fn schema(&self) -> Schema;

    fn validate(&self, _config: &Object, _found: &mut Vec<Diagnostic>) {}

    fn open(&self, cx: &Context<Self::Client>, config: Object) -> impl Future<Output = Result<Opened>> + Send;

    /// Called at [`Opened::renew_at`].
    fn renew(&self, _cx: &Context<Self::Client>, private: Private) -> impl Future<Output = Result<Renewed>> + Send {
        async { Ok(Renewed { private, renew_at: None }) }
    }

    /// Called at the end of the run.
    fn close(&self, _cx: &Context<Self::Client>, _private: Private) -> impl Future<Output = Result<()>> + Send {
        async { Ok(()) }
    }
}

/// What the provider keeps with a state and OpenTofu does not show. It is saved in plain text: no place for secrets.
#[derive(Clone, Default, PartialEq)]
pub struct Private(pub BTreeMap<String, Json>);

impl fmt::Debug for Private {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Private").field(&self.0.keys()).finish()
    }
}

/// A resource as it is saved.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub attributes: Object,
    pub private: Private,
}

impl From<Object> for State {
    fn from(attributes: Object) -> Self {
        Self { attributes, private: Private::default() }
    }
}

/// A change to make.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Change {
    /// The state before; none when creating.
    pub prior: Option<Object>,
    /// The state to reach. What is known in it must be in the result as it is; what is unknown gets its value now.
    pub planned: Object,
    /// The configuration – the only place write-only attributes are in.
    pub config: Object,
    /// From the plan.
    pub private: Private,
}

impl Change {
    /// The planned attributes with the plan's private data, to fill in and hand back.
    pub fn into_state(self) -> State {
        State { attributes: self.planned, private: self.private }
    }
}

/// What names the object to import.
#[derive(Debug, Clone)]
pub enum Import {
    /// The text the person gave.
    Id(String),
    /// The attributes of [`Resource::identity`].
    Identity(Object),
}

/// The state of a resource that becomes one of another type.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Moved {
    /// The address of its provider, such as `registry.opentofu.org/kernoid/kernoid`.
    pub provider: String,
    pub resource: String,
    pub version: i64,
    pub state: Json,
}

/// An ephemeral resource that was opened.
#[derive(Debug, Clone, Default)]
pub struct Opened {
    pub result: Object,
    /// Handed to `renew` and `close`. It stays in memory.
    pub private: Private,
    pub renew_at: Option<SystemTime>,
}

#[derive(Debug, Clone, Default)]
pub struct Renewed {
    pub private: Private,
    pub renew_at: Option<SystemTime>,
}

/// Whether the person has cancelled the run.
#[derive(Debug, Clone)]
pub struct Cancel(pub(crate) watch::Receiver<bool>);

impl Cancel {
    pub fn is_cancelled(&self) -> bool {
        *self.0.borrow()
    }

    /// Returns once the run is cancelled – for `tokio::select!` around what takes long.
    pub async fn cancelled(&self) {
        if self.0.clone().wait_for(|cancelled| *cancelled).await.is_err() {
            // The request is over and nobody will cancel it.
            std::future::pending().await
        }
    }
}

/// What a request comes with.
pub struct Context<C> {
    pub(crate) client: std::result::Result<Arc<C>, &'static str>,
    /// A change that has begun is finished, or handed over with [`Error::with_state`].
    pub cancel: Cancel,
    pub(crate) warnings: Mutex<Vec<Diagnostic>>,
}

impl<C> Context<C> {
    /// The client [`Provider::configure`] made, or why there is none.
    pub fn client(&self) -> Result<&C> {
        self.client.as_deref().map_err(|why| Error::new("The provider is not configured", *why))
    }

    /// Shows a warning; the operation still succeeds.
    pub fn warn(&self, summary: impl Into<String>, detail: impl Into<String>) {
        self.warnings.lock().expect("not poisoned").push(Diagnostic::warning(summary, detail));
    }
}

impl<C> fmt::Debug for Context<C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Context").field("client", &type_name::<C>()).finish_non_exhaustive()
    }
}

pub(crate) type Boxed<'a, T> = Pin<Box<dyn Future<Output = Result<T>> + Send + 'a>>;

/// The traits with boxed futures, so that a provider holds resources of many types.
pub(crate) trait AnyResource<C>: Send + Sync {
    fn identity(&self) -> &'static [&'static str];
    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>);
    fn plan<'a>(&'a self, cx: &'a Context<C>, plan: &'a mut Plan) -> Boxed<'a, ()>;
    fn create<'a>(&'a self, cx: &'a Context<C>, change: Change) -> Boxed<'a, State>;
    fn read<'a>(&'a self, cx: &'a Context<C>, state: State) -> Boxed<'a, Option<State>>;
    fn update<'a>(&'a self, cx: &'a Context<C>, change: Change) -> Boxed<'a, State>;
    fn delete<'a>(&'a self, cx: &'a Context<C>, state: State) -> Boxed<'a, ()>;
    fn import<'a>(&'a self, cx: &'a Context<C>, of: Import) -> Boxed<'a, State>;
    fn upgrade(&self, version: i64, state: Json) -> Result<Json>;
    fn take_over(&self, from: Moved) -> Option<Result<State>>;
}

impl<R: Resource> AnyResource<R::Client> for R {
    fn identity(&self) -> &'static [&'static str] {
        Resource::identity(self)
    }
    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        Resource::validate(self, config, found);
    }
    fn plan<'a>(&'a self, cx: &'a Context<R::Client>, plan: &'a mut Plan) -> Boxed<'a, ()> {
        Box::pin(Resource::plan(self, cx, plan))
    }
    fn create<'a>(&'a self, cx: &'a Context<R::Client>, change: Change) -> Boxed<'a, State> {
        Box::pin(Resource::create(self, cx, change))
    }
    fn read<'a>(&'a self, cx: &'a Context<R::Client>, state: State) -> Boxed<'a, Option<State>> {
        Box::pin(Resource::read(self, cx, state))
    }
    fn update<'a>(&'a self, cx: &'a Context<R::Client>, change: Change) -> Boxed<'a, State> {
        Box::pin(Resource::update(self, cx, change))
    }
    fn delete<'a>(&'a self, cx: &'a Context<R::Client>, state: State) -> Boxed<'a, ()> {
        Box::pin(Resource::delete(self, cx, state))
    }
    fn import<'a>(&'a self, cx: &'a Context<R::Client>, of: Import) -> Boxed<'a, State> {
        Box::pin(Resource::import(self, cx, of))
    }
    fn upgrade(&self, version: i64, state: Json) -> Result<Json> {
        Resource::upgrade(self, version, state)
    }
    fn take_over(&self, from: Moved) -> Option<Result<State>> {
        Resource::take_over(self, from)
    }
}

pub(crate) trait AnyDataSource<C>: Send + Sync {
    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>);
    fn read<'a>(&'a self, cx: &'a Context<C>, config: Object) -> Boxed<'a, Object>;
}

impl<D: DataSource> AnyDataSource<D::Client> for D {
    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        DataSource::validate(self, config, found);
    }
    fn read<'a>(&'a self, cx: &'a Context<D::Client>, config: Object) -> Boxed<'a, Object> {
        Box::pin(DataSource::read(self, cx, config))
    }
}

pub(crate) trait AnyEphemeral<C>: Send + Sync {
    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>);
    fn open<'a>(&'a self, cx: &'a Context<C>, config: Object) -> Boxed<'a, Opened>;
    fn renew<'a>(&'a self, cx: &'a Context<C>, private: Private) -> Boxed<'a, Renewed>;
    fn close<'a>(&'a self, cx: &'a Context<C>, private: Private) -> Boxed<'a, ()>;
}

impl<E: Ephemeral> AnyEphemeral<E::Client> for E {
    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        Ephemeral::validate(self, config, found);
    }
    fn open<'a>(&'a self, cx: &'a Context<E::Client>, config: Object) -> Boxed<'a, Opened> {
        Box::pin(Ephemeral::open(self, cx, config))
    }
    fn renew<'a>(&'a self, cx: &'a Context<E::Client>, private: Private) -> Boxed<'a, Renewed> {
        Box::pin(Ephemeral::renew(self, cx, private))
    }
    fn close<'a>(&'a self, cx: &'a Context<E::Client>, private: Private) -> Boxed<'a, ()> {
        Box::pin(Ephemeral::close(self, cx, private))
    }
}
