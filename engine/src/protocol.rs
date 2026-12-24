// SPDX-License-Identifier: MIT
//! The provider service of the plugin protocol, version 6 (`tfplugin6.10.proto` of OpenTofu 1.13): what each request
//! asks and each response answers. The messages are read and written field by field; the numbers are the protocol's.

use std::{
    any::type_name,
    collections::BTreeMap,
    fmt,
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use kernoid_codec::protobuf::{self, Field, Writer};
use tokio::sync::watch;

use crate::{
    diagnostics::{Diagnostic, Error, Path, Step},
    grpc::{Code, Service, Status},
    json,
    log::{Level, log},
    msgpack, plan,
    provider::{
        AnyDataSource, AnyEphemeral, AnyResource, Cancel, Change, Context, DataSource, Ephemeral, Import, Moved,
        Private, Provider, Resource, State,
    },
    schema::{self, Attribute, Kind, Schema, Use},
    value::{Object, Type, Value},
};

type Reply = Result<Writer, Status>;

struct Entry<T: ?Sized> {
    schema: Schema,
    ty: Type,
    of: Box<T>,
}

impl<T: ?Sized> Entry<T> {
    fn new(schema: Schema, of: Box<T>) -> Self {
        Self { ty: schema.ty(), schema, of }
    }
}

enum Client<C> {
    Missing(&'static str),
    Ready(Arc<C>),
}

/// A provider with its resources, ready to be served.
pub struct Plugin<P: Provider> {
    provider: P,
    schema: Schema,
    client: RwLock<Client<P::Client>>,
    resources: BTreeMap<String, Entry<dyn AnyResource<P::Client>>>,
    data_sources: BTreeMap<String, Entry<dyn AnyDataSource<P::Client>>>,
    ephemerals: BTreeMap<String, Entry<dyn AnyEphemeral<P::Client>>>,
    /// The requests being worked on, to tell them when the person cancels.
    running: Mutex<BTreeMap<u64, watch::Sender<bool>>>,
    next: AtomicU64,
}

impl<P: Provider> fmt::Debug for Plugin<P> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Plugin").field(&type_name::<P>()).finish()
    }
}

impl<P: Provider> Plugin<P> {
    pub fn new(provider: P) -> Self {
        Self {
            schema: provider.schema(),
            provider,
            client: RwLock::new(Client::Missing("It has not been given its configuration.")),
            resources: BTreeMap::new(),
            data_sources: BTreeMap::new(),
            ephemerals: BTreeMap::new(),
            running: Mutex::default(),
            next: AtomicU64::new(0),
        }
    }

    /// Adds a resource type; its name starts with the provider's and `_`.
    pub fn resource(mut self, name: &str, resource: impl Resource<Client = P::Client>) -> Self {
        let entry = Entry::new(Resource::schema(&resource), Box::new(resource) as Box<dyn AnyResource<_>>);
        self.resources.insert(name.to_owned(), entry);
        self
    }

    pub fn data_source(mut self, name: &str, source: impl DataSource<Client = P::Client>) -> Self {
        let entry = Entry::new(DataSource::schema(&source), Box::new(source) as Box<dyn AnyDataSource<_>>);
        self.data_sources.insert(name.to_owned(), entry);
        self
    }

    pub fn ephemeral(mut self, name: &str, ephemeral: impl Ephemeral<Client = P::Client>) -> Self {
        let entry = Entry::new(Ephemeral::schema(&ephemeral), Box::new(ephemeral) as Box<dyn AnyEphemeral<_>>);
        self.ephemerals.insert(name.to_owned(), entry);
        self
    }

    /// Mistakes in the schemas. A provider's tests assert that there are none; one with mistakes refuses to work.
    pub fn problems(&self) -> Vec<String> {
        let mut found = Vec::new();
        schema::problems(&self.schema.attributes, Use::Provider, false, "provider ", &mut found);
        for (name, entry) in &self.resources {
            schema::problems(&entry.schema.attributes, Use::Resource, false, &format!("{name} "), &mut found);
            for part in entry.of.identity() {
                let attribute = entry.schema.attributes.iter().find(|attribute| attribute.name == *part);
                if !matches!(attribute, Some(Attribute { kind: Kind::Plain(ty), .. }) if !ty.has_dynamic()) {
                    found.push(format!("{name} {part}: the identity is made of plain attributes of the schema"));
                }
            }
        }
        let others = self.data_sources.iter().map(|(name, entry)| (name, &entry.schema));
        for (name, schema) in others.chain(self.ephemerals.iter().map(|(name, entry)| (name, &entry.schema))) {
            schema::problems(&schema.attributes, Use::Other, false, &format!("{name} "), &mut found);
        }
        found
    }

    /// The provider's own schema, then those of its resources, data sources and ephemeral resources by their names: for
    /// its pages.
    pub fn described(&self) -> (&Schema, [BTreeMap<&str, &Schema>; 3]) {
        fn of<T: ?Sized>(entries: &BTreeMap<String, Entry<T>>) -> BTreeMap<&str, &Schema> {
            entries.iter().map(|(name, entry)| (name.as_str(), &entry.schema)).collect()
        }
        (&self.schema, [of(&self.resources), of(&self.data_sources), of(&self.ephemerals)])
    }

    fn context(&self, cancel: &Cancel) -> Context<P::Client> {
        let client = match &*self.client.read().expect("not poisoned") {
            Client::Missing(why) => Err(*why),
            Client::Ready(client) => Ok(client.clone()),
        };
        Context { client, cancel: cancel.clone(), warnings: Mutex::default() }
    }

    async fn answer(&self, method: &str, request: &[u8], cancel: Cancel) -> Reply {
        let request = Message::read(request)?;
        match method {
            "GetMetadata" => self.metadata(),
            "GetProviderSchema" => self.schemas(),
            "GetResourceIdentitySchemas" => self.identity_schemas(),
            "ValidateProviderConfig" => {
                let config = request.object(1, &self.schema.ty())?.unwrap_or_default();
                let mut found = Vec::new();
                self.schema.validate(&config, &mut found);
                self.provider.validate(&config, &mut found);
                Ok(reply(2, &found))
            }
            "ConfigureProvider" => self.configure(&request, cancel).await,
            "ValidateResourceConfig" => {
                let entry = find(&self.resources, &request)?;
                let config = request.object(2, &entry.ty)?.unwrap_or_default();
                let mut found = Vec::new();
                let capabilities = Message::read(request.bytes(3))?;
                let given = |attribute: &&Attribute| attribute.write_only && !config.value(&attribute.name).is_null();
                if let Some(attribute) = entry.schema.attributes.iter().find(given)
                    && !capabilities.flag(2)
                {
                    let detail = "This version of OpenTofu cannot keep a write-only attribute out of the state. \
                                  Version 1.11 or later can.";
                    let at = Path::attribute(&attribute.name);
                    found.push(Diagnostic::error("OpenTofu is too old", detail).at(at));
                }
                entry.schema.validate(&config, &mut found);
                entry.of.validate(&config, &mut found);
                Ok(reply(1, &found))
            }
            "ValidateDataResourceConfig" => {
                let entry = find(&self.data_sources, &request)?;
                let config = request.object(2, &entry.ty)?.unwrap_or_default();
                let mut found = Vec::new();
                entry.schema.validate(&config, &mut found);
                entry.of.validate(&config, &mut found);
                Ok(reply(1, &found))
            }
            "ValidateEphemeralResourceConfig" => {
                let entry = find(&self.ephemerals, &request)?;
                let config = request.object(2, &entry.ty)?.unwrap_or_default();
                let mut found = Vec::new();
                entry.schema.validate(&config, &mut found);
                entry.of.validate(&config, &mut found);
                Ok(reply(1, &found))
            }
            "UpgradeResourceState" => self.upgrade_state(&request),
            "UpgradeResourceIdentity" => self.upgrade_identity(&request),
            "ReadResource" => self.read(&request, cancel).await,
            "PlanResourceChange" => self.plan(&request, cancel).await,
            "ApplyResourceChange" => self.apply(&request, cancel).await,
            "ImportResourceState" => self.import(&request, cancel).await,
            "MoveResourceState" => self.take_over(&request),
            "ReadDataSource" => {
                let entry = find(&self.data_sources, &request)?;
                let config = request.object(2, &entry.ty)?.unwrap_or_default();
                let cx = self.context(&cancel);
                let result = entry.of.read(&cx, config).await;
                Ok(filled(result, &entry.schema, &entry.ty, cx, 1, 2, |_, _| ()))
            }
            "OpenEphemeralResource" => {
                let entry = find(&self.ephemerals, &request)?;
                let config = request.object(2, &entry.ty)?.unwrap_or_default();
                let cx = self.context(&cancel);
                let opened = entry.of.open(&cx, config).await;
                let (result, rest) = match opened {
                    Ok(opened) => (Ok(opened.result), Some((opened.private, opened.renew_at))),
                    Err(error) => (Err(error), None),
                };
                Ok(filled(result, &entry.schema, &entry.ty, cx, 3, 1, |out, _| {
                    if let Some((private, renew_at)) = &rest {
                        write_time(out, 2, *renew_at);
                        out.bytes(4, &private_bytes(private));
                    }
                }))
            }
            "RenewEphemeralResource" => {
                let entry = find(&self.ephemerals, &request)?;
                let cx = self.context(&cancel);
                let renewed = entry.of.renew(&cx, request.private(2)?).await;
                let mut out = Writer::new();
                let error = match renewed {
                    Ok(renewed) => {
                        write_time(&mut out, 2, renewed.renew_at);
                        out.bytes(3, &private_bytes(&renewed.private));
                        None
                    }
                    Err(error) => Some(error),
                };
                write_all(&mut out, 1, &diagnostics(cx, error));
                Ok(out)
            }
            "CloseEphemeralResource" => {
                let entry = find(&self.ephemerals, &request)?;
                let cx = self.context(&cancel);
                let closed = entry.of.close(&cx, request.private(2)?).await;
                Ok(reply(1, &diagnostics(cx, closed.err())))
            }
            "StopProvider" => {
                for running in self.running.lock().expect("not poisoned").values() {
                    running.send_replace(true);
                }
                Ok(Writer::new())
            }
            // No functions; list resources, state stores and actions are not OpenTofu's.
            "GetFunctions" => Ok(Writer::new()),
            _ => Err(Status::new(Code::Unimplemented, format!("{method} is not supported"))),
        }
    }

    fn metadata(&self) -> Reply {
        let mut out = Writer::new();
        out.message(1, capabilities);
        let names = [(3, self.data_sources.keys().collect::<Vec<_>>()), (4, self.resources.keys().collect())];
        for (field, names) in names.into_iter().chain([(6, self.ephemerals.keys().collect())]) {
            names.into_iter().for_each(|name| out.message(field, |out| out.string(1, name)));
        }
        Ok(out)
    }

    fn schemas(&self) -> Reply {
        let mut out = Writer::new();
        self.schema.write(1, &mut out);
        let mut entry = |field, name: &str, schema: &Schema| {
            out.message(field, |out| {
                out.string(1, name);
                schema.write(2, out);
            });
        };
        self.resources.iter().for_each(|(name, of)| entry(2, name, &of.schema));
        self.data_sources.iter().for_each(|(name, of)| entry(3, name, &of.schema));
        self.ephemerals.iter().for_each(|(name, of)| entry(8, name, &of.schema));
        let problems = self.problems().into_iter();
        write_all(&mut out, 4, &problems.map(|what| Diagnostic::error("Invalid schema", what)).collect::<Vec<_>>());
        out.message(6, capabilities);
        Ok(out)
    }

    fn identity_schemas(&self) -> Reply {
        let mut out = Writer::new();
        for (name, entry) in &self.resources {
            let Some(Type::Object(types)) = identity_type(entry) else { continue };
            out.message(1, |out| {
                out.string(1, name);
                out.message(2, |out| {
                    for (name, ty) in &types {
                        out.message(2, |out| {
                            out.string(1, name);
                            out.string(2, &ty.to_json().to_string());
                            out.bool(3, true);
                        });
                    }
                });
            });
        }
        Ok(out)
    }

    async fn configure(&self, request: &Message<'_>, cancel: Cancel) -> Reply {
        let config = request.object(2, &self.schema.ty())?.unwrap_or_default();
        if !config.is_wholly_known() {
            let why = "Its configuration depends on something that is known only after an apply. Create that first, for \
                       example with -target.";
            *self.client.write().expect("not poisoned") = Client::Missing(why);
            return Ok(Writer::new());
        }
        let cx = Context { client: Ok(Arc::new(())), cancel, warnings: Mutex::default() };
        let configured = self.provider.configure(&cx, config).await;
        let error = match configured {
            Ok(client) => {
                *self.client.write().expect("not poisoned") = Client::Ready(Arc::new(client));
                None
            }
            Err(error) => Some(error),
        };
        Ok(reply(1, &diagnostics(cx, error)))
    }

    fn upgrade_state(&self, request: &Message<'_>) -> Reply {
        let entry = find(&self.resources, request)?;
        let version = request.int(2);
        let raw = Message::read(request.bytes(3))?;
        let result = upgraded(entry, version, raw.bytes(1));
        let mut out = Writer::new();
        let found = match result {
            Ok(mut state) => {
                plan::without_write_only(&entry.schema.attributes, &mut state);
                write_value(&mut out, 1, &state.into(), &entry.ty).err()
            }
            Err(error) => Some(error),
        };
        write_all(&mut out, 2, &found.map(|error| error.diagnostics).unwrap_or_default());
        Ok(out)
    }

    fn upgrade_identity(&self, request: &Message<'_>) -> Reply {
        let entry = find(&self.resources, request)?;
        let ty = identity_type(entry).ok_or_else(|| Status::invalid("the type has no identity"))?;
        let raw = Message::read(request.bytes(3))?;
        let identity = json::decode(raw.bytes(1), &ty).map_err(Status::invalid)?;
        let mut out = Writer::new();
        let mut written = Ok(());
        out.message(1, |out| written = write_value(out, 1, &identity, &ty));
        written.map_err(Status::invalid)?;
        Ok(out)
    }

    async fn read(&self, request: &Message<'_>, cancel: Cancel) -> Reply {
        let entry = find(&self.resources, request)?;
        let mut out = Writer::new();
        let Some(attributes) = request.object(2, &entry.ty)? else {
            write_value(&mut out, 1, &Value::Null, &entry.ty).map_err(Status::invalid)?;
            return Ok(out);
        };
        let before = State { attributes, private: request.private(3)? };
        let cx = self.context(&cancel);
        let (state, error) = match entry.of.read(&cx, before.clone()).await {
            Ok(state) => (state, None),
            Err(error) => (Some(before), Some(error)),
        };
        let mut found = diagnostics(cx, error);
        write_state(&mut out, entry, state, [1, 3, 5], &mut found);
        write_all(&mut out, 2, &found);
        Ok(out)
    }

    async fn plan(&self, request: &Message<'_>, cancel: Cancel) -> Reply {
        let entry = find(&self.resources, request)?;
        let attributes = &entry.schema.attributes;
        let mut out = Writer::new();
        let Some(proposed) = request.object(3, &entry.ty)? else {
            // Deleting: nothing remains.
            write_value(&mut out, 1, &Value::Null, &entry.ty).map_err(Status::invalid)?;
            out.bytes(3, request.bytes(5));
            return Ok(out);
        };
        let prior = request.object(2, &entry.ty)?;
        let config = request.object(4, &entry.ty)?.unwrap_or_default();
        let planned = plan::planned(attributes, prior.as_ref(), &config, proposed);
        let mut plan = plan::Plan { prior, config, planned, replaces: Vec::new(), private: request.private(5)? };
        let cx = self.context(&cancel);
        let error = entry.of.plan(&cx, &mut plan).await.err();
        plan::without_write_only(attributes, &mut plan.planned);
        if let Some(prior) = &plan.prior {
            plan::replaced(attributes, prior, &plan.planned, &Path::default(), &mut plan.replaces);
        }
        let mut found = diagnostics(cx, error);
        write_identity(&mut out, 7, entry, &plan.planned);
        if let Err(error) = write_value(&mut out, 1, &plan.planned.into(), &entry.ty) {
            found.extend(error.diagnostics);
        }
        plan.replaces.iter().for_each(|path| out.message(2, |out| path.write(out)));
        out.bytes(3, &private_bytes(&plan.private));
        write_all(&mut out, 4, &found);
        Ok(out)
    }

    async fn apply(&self, request: &Message<'_>, cancel: Cancel) -> Reply {
        let entry = find(&self.resources, request)?;
        let prior = request.object(2, &entry.ty)?;
        let planned = request.object(3, &entry.ty)?;
        let config = request.object(4, &entry.ty)?.unwrap_or_default();
        let private = request.private(5)?;
        let cx = self.context(&cancel);
        // What is saved if the operation fails and hands nothing over.
        let before = prior.clone().map(|attributes| State { attributes, private: private.clone() });
        let result = match (prior, planned) {
            (None, None) => Ok(None),
            (Some(attributes), None) => entry.of.delete(&cx, State { attributes, private }).await.map(|()| None),
            (prior, Some(planned)) => {
                let creates = prior.is_none();
                let change = Change { prior, planned, config, private };
                let done = if creates { entry.of.create(&cx, change) } else { entry.of.update(&cx, change) };
                done.await.map(Some)
            }
        };
        let (state, error) = match result {
            Ok(state) => (state, None),
            Err(mut error) => (error.state.take().map(|state| *state).or(before), Some(error)),
        };
        let mut found = diagnostics(cx, error);
        let mut out = Writer::new();
        write_state(&mut out, entry, state, [1, 2, 5], &mut found);
        write_all(&mut out, 3, &found);
        Ok(out)
    }

    async fn import(&self, request: &Message<'_>, cancel: Cancel) -> Reply {
        let entry = find(&self.resources, request)?;
        let identity = Message::read(request.bytes(4))?;
        let of = match identity_type(entry) {
            Some(ty) if identity.has(1) => Import::Identity(identity.object(1, &ty)?.unwrap_or_default()),
            _ => Import::Id(request.string(2)?),
        };
        let cx = self.context(&cancel);
        let (state, error) = match entry.of.import(&cx, of).await {
            Ok(state) => (Some(state), None),
            Err(error) => (None, Some(error)),
        };
        let mut found = diagnostics(cx, error);
        let mut out = Writer::new();
        if let Some(state) = state {
            out.message(1, |out| {
                out.bytes(1, request.bytes(1));
                write_state(out, entry, Some(state), [2, 3, 4], &mut found);
            });
        }
        write_all(&mut out, 2, &found);
        Ok(out)
    }

    fn take_over(&self, request: &Message<'_>) -> Reply {
        let name = request.string(5)?;
        let entry = self.resources.get(&name).ok_or_else(|| Status::invalid("an unknown type"))?;
        let raw = Message::read(request.bytes(4))?;
        let moved = Moved {
            provider: request.string(1)?,
            resource: request.string(2)?,
            version: request.int(3),
            state: serde_json::from_slice(raw.bytes(1)).map_err(|_| Status::invalid("the state is not JSON"))?,
        };
        let unsupported = || {
            let detail = format!("The state of a {} does not become that of a {name}.", moved.resource);
            Error::new("Move not supported", detail)
        };
        let error = unsupported();
        let (state, error) = match entry.of.take_over(moved).unwrap_or(Err(error)) {
            Ok(state) => (Some(state), None),
            Err(error) => (None, Some(error)),
        };
        let mut found = error.map(|error| error.diagnostics).unwrap_or_default();
        let mut out = Writer::new();
        write_state(&mut out, entry, state, [1, 3, 4], &mut found);
        write_all(&mut out, 2, &found);
        Ok(out)
    }
}

impl<P: Provider> Service for Plugin<P> {
    fn call(
        self: Arc<Self>,
        method: String,
        request: Vec<u8>,
        cancel: watch::Sender<bool>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, Status>> + Send>> {
        Box::pin(async move {
            let receiver = Cancel(cancel.subscribe());
            let id = self.next.fetch_add(1, Ordering::Relaxed);
            // StopProvider is no work that could be cancelled – it would tell itself.
            if method != "StopProvider" {
                self.running.lock().expect("not poisoned").insert(id, cancel);
            }
            let _running = Running(&self.running, id);
            self.answer(&method, &request, receiver).await.map(Writer::into_bytes)
        })
    }
}

/// Takes a request off the list however it ends.
struct Running<'a>(&'a Mutex<BTreeMap<u64, watch::Sender<bool>>>, u64);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        if let Ok(mut running) = self.0.lock() {
            running.remove(&self.1);
        }
    }
}

fn find<'a, T: ?Sized>(entries: &'a BTreeMap<String, Entry<T>>, request: &Message<'_>) -> Result<&'a Entry<T>, Status> {
    let name = request.string(1)?;
    log(Level::Trace, "for the type", &[("type", &name)]);
    entries.get(&name).ok_or_else(|| Status::invalid(format!("the provider has no type \"{name}\"")))
}

fn identity_type<C>(entry: &Entry<dyn AnyResource<C>>) -> Option<Type> {
    let names = entry.of.identity();
    let Type::Object(types) = &entry.ty else { return None };
    let types: BTreeMap<_, _> =
        names.iter().filter_map(|name| Some((name.to_string(), types.get(*name)?.clone()))).collect();
    (!types.is_empty()).then_some(Type::Object(types))
}

/// The stored state in the shape of the current schema.
fn upgraded<C>(entry: &Entry<dyn AnyResource<C>>, version: i64, raw: &[u8]) -> Result<Object, Error> {
    if raw.is_empty() {
        return Err(Error::new("State of an unknown form", "The state was saved by Terraform 0.11 or earlier."));
    }
    let unreadable = |_| Error::new("The state cannot be read", "It is not of the form the resource's schema has.");
    let current = entry.schema.version;
    let value = if version == current {
        json::decode(raw, &entry.ty).map_err(unreadable)?
    } else if version > current {
        let detail = format!("It has version {version} of the schema; this provider knows {current}. Use a newer one.");
        return Err(Error::new("The state is of a newer provider", detail));
    } else {
        let state =
            serde_json::from_slice(raw).map_err(|_| Error::new("The state cannot be read", "It is not JSON."))?;
        let state = entry.of.upgrade(version, state)?;
        json::decode(state.to_string().as_bytes(), &entry.ty).map_err(unreadable)?
    };
    match value {
        Value::Map(attributes) => Ok(Object(attributes)),
        _ => Err(Error::new("The state cannot be read", "It is empty.")),
    }
}

/// A request: its fields; of one that comes twice the last counts.
struct Message<'a>(Vec<(u32, Field<'a>)>);

impl<'a> Message<'a> {
    fn read(bytes: &'a [u8]) -> Result<Self, Status> {
        protobuf::fields(bytes).map(Self).map_err(Status::invalid)
    }

    fn field(&self, number: u32) -> Option<Field<'a>> {
        self.0.iter().rev().find(|(field, _)| *field == number).map(|(_, value)| *value)
    }

    fn has(&self, number: u32) -> bool {
        self.field(number).is_some()
    }

    fn bytes(&self, number: u32) -> &'a [u8] {
        match self.field(number) {
            Some(Field::Len(bytes)) => bytes,
            _ => &[],
        }
    }

    fn string(&self, number: u32) -> Result<String, Status> {
        String::from_utf8(self.bytes(number).to_vec()).map_err(|_| Status::invalid("a text that is not UTF-8"))
    }

    fn int(&self, number: u32) -> i64 {
        match self.field(number) {
            Some(Field::Varint(value)) => value as i64,
            _ => 0,
        }
    }

    fn flag(&self, number: u32) -> bool {
        self.int(number) != 0
    }

    /// A `DynamicValue` that is an object, or none if it is null or missing.
    fn object(&self, number: u32, ty: &Type) -> Result<Option<Object>, Status> {
        let value = Message::read(self.bytes(number))?;
        let value = match (value.bytes(1), value.bytes(2)) {
            ([], []) => return Ok(None),
            ([], text) => json::decode(text, ty),
            (bytes, _) => msgpack::decode(bytes, ty),
        };
        match value.map_err(Status::invalid)? {
            Value::Null => Ok(None),
            Value::Map(attributes) => Ok(Some(Object(attributes))),
            _ => Err(Status::invalid("an object was expected")),
        }
    }

    fn private(&self, number: u32) -> Result<Private, Status> {
        match self.bytes(number) {
            [] => Ok(Private::default()),
            bytes => serde_json::from_slice(bytes)
                .map(Private)
                .map_err(|_| Status::invalid("the private data is not this provider's")),
        }
    }
}

fn private_bytes(private: &Private) -> Vec<u8> {
    if private.0.is_empty() { Vec::new() } else { serde_json::to_vec(&private.0).expect("JSON values") }
}

fn capabilities(out: &mut Writer) {
    // get_provider_schema_optional and move_resource_state; plan_destroy is left out, the plan of a deletion is empty.
    out.bool(2, true);
    out.bool(3, true);
}

fn write_all(out: &mut Writer, field: u32, found: &[Diagnostic]) {
    found.iter().for_each(|diagnostic| diagnostic.write(field, out));
}

/// A response of diagnostics alone.
fn reply(field: u32, found: &[Diagnostic]) -> Writer {
    let mut out = Writer::new();
    write_all(&mut out, field, found);
    out
}

fn diagnostics<C>(cx: Context<C>, error: Option<Error>) -> Vec<Diagnostic> {
    let mut found = cx.warnings.into_inner().expect("not poisoned");
    if let Some(error) = error {
        let before = found.len();
        found.extend(error.diagnostics);
        // An error is an error, even if its author named none.
        if !found[before..].iter().any(|diagnostic| diagnostic.is_error) {
            found.push(Diagnostic::error("The operation failed", "The provider gave no reason."));
        }
    }
    found
}

fn write_value(out: &mut Writer, field: u32, value: &Value, ty: &Type) -> Result<(), Error> {
    let bytes = msgpack::encode(value, ty).map_err(|invalid| {
        Error::new("The provider made a value its schema does not allow", format!("{invalid}. This is a bug in it."))
    })?;
    out.message(field, |out| out.bytes(1, &bytes));
    Ok(())
}

fn write_time(out: &mut Writer, field: u32, time: Option<SystemTime>) {
    if let Some(since) = time.and_then(|time| time.duration_since(UNIX_EPOCH).ok()) {
        out.message(field, |out| {
            out.uint(1, since.as_secs());
            out.uint(2, since.subsec_nanos().into());
        });
    }
}

/// `ResourceIdentityData`, once all of it is known.
fn write_identity<C>(out: &mut Writer, field: u32, entry: &Entry<dyn AnyResource<C>>, state: &Object) {
    let Some(ty @ Type::Object(_)) = identity_type(entry) else { return };
    let mut identity = Object::new();
    for name in entry.of.identity() {
        identity.set(*name, state.value(name).clone());
    }
    if identity.iter().all(|(_, value)| value.is_wholly_known() && !value.is_null())
        && let Ok(bytes) = msgpack::encode(&identity.into(), &ty)
    {
        out.message(field, |out| out.message(1, |out| out.bytes(1, &bytes)));
    }
}

/// The result of an operation in the fields for the state, the private data and the identity. An object that exists is
/// never lost over a mistake in its state: what does not fit is reported and left out.
fn write_state<C>(
    out: &mut Writer,
    entry: &Entry<dyn AnyResource<C>>,
    state: Option<State>,
    [field, private, identity]: [u32; 3],
    found: &mut Vec<Diagnostic>,
) {
    let Some(mut state) = state else {
        write_value(out, field, &Value::Null, &entry.ty).expect("null is of every type");
        return;
    };
    let mut attributes = std::mem::take(&mut state.attributes);
    plan::without_write_only(&entry.schema.attributes, &mut attributes);
    // After a failure, what was not reached is no mistake.
    let failed = found.iter().any(|diagnostic| diagnostic.is_error);
    let Type::Object(types) = &entry.ty else { return };
    attributes.0.retain(|name, value| {
        let mut mistake = |what: String| {
            let detail = format!("{what}. This is a bug in the provider.");
            found.push(Diagnostic::error("The provider made an invalid state", detail).at(Path::attribute(name)));
        };
        if !value.is_wholly_known() {
            if !failed {
                mistake(format!("\"{name}\" is still unknown"));
            }
            value.unknown_as_null();
        }
        match types.get(name).map(|ty| msgpack::encode(value, ty)) {
            Some(Ok(_)) => true,
            Some(Err(invalid)) => {
                mistake(format!("In \"{name}\", {invalid}"));
                false
            }
            None => {
                mistake(format!("\"{name}\" is not in the schema"));
                false
            }
        }
    });
    write_identity(out, identity, entry, &attributes);
    if let Err(error) = write_value(out, field, &attributes.into(), &entry.ty) {
        found.extend(error.diagnostics);
    }
    out.bytes(private, &private_bytes(&state.private));
}

/// The response of a data source or an ephemeral resource: its attributes in `field`, `rest` if it succeeded.
fn filled<C>(
    result: Result<Object, Error>,
    schema: &Schema,
    ty: &Type,
    cx: Context<C>,
    field: u32,
    found: u32,
    rest: impl FnOnce(&mut Writer, &Object),
) -> Writer {
    let mut out = Writer::new();
    let error = match result {
        Ok(object) => {
            rest(&mut out, &object);
            let unknown = schema.attributes.iter().find(|of| !object.value(&of.name).is_wholly_known());
            match unknown {
                Some(attribute) => {
                    let detail = format!("\"{}\" is still unknown. This is a bug in the provider.", attribute.name);
                    let at = Path(vec![Step::Attribute(attribute.name.clone())]);
                    Some(Diagnostic::error("The provider gave an invalid result", detail).at(at).into())
                }
                None => write_value(&mut out, field, &object.into(), ty).err(),
            }
        }
        Err(error) => Some(error),
    };
    write_all(&mut out, found, &diagnostics(cx, error));
    out
}
