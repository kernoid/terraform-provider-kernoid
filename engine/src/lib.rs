// SPDX-License-Identifier: MIT
//! Writing OpenTofu providers in Rust. The crate speaks the plugin protocol, version 6 – handshake, TLS, gRPC,
//! MessagePack – and applies the rules of a plan; a provider describes schemas and does the work.
//!
//! - [`Provider`] makes a client from the `provider` block; [`Plugin`] collects it with its resources; [`run`] is `main`.
//! - [`Resource`], [`DataSource`] and [`Ephemeral`] are traits of `async fn`s over an [`Object`] of attributes.
//! - [`Schema`] and [`Attribute`] say what there is, what is computed, kept, defaulted, secret, or replaces the object.
//! - [`Error`] is one [`Diagnostic`] or more, each of which may point at an attribute.
//!
//! Written from the protocol's description in OpenTofu (`docs/plugin-protocol`) and go-plugin's documentation; no
//! file of either is part of it.

/// The code in the guide compiles.
#[cfg(doctest)]
#[doc = include_str!("../../docs/writing-resources.md")]
struct Guide;

mod diagnostics;
mod grpc;
mod handshake;
mod json;
mod log;
mod msgpack;
mod pages;
mod plan;
mod protocol;
mod provider;
mod schema;
mod serve;
mod value;

pub use diagnostics::{Diagnostic, Error, Path, Step};
pub use log::{Level, log};
pub use plan::Plan;
pub use protocol::Plugin;
pub use provider::{
    Cancel, Change, Context, DataSource, Ephemeral, Import, Moved, Opened, Private, Provider, Renewed, Resource,
    Result, State,
};
pub use schema::{Attribute, Nesting, Schema};
pub use serve::run;
pub use value::{FromValue, Invalid, Maybe, Number, Object, Refinement, Type, Value};
