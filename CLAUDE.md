<!-- SPDX-License-Identifier: MIT -->
# CLAUDE.md – terraform-provider-kernoid

Rules for working in this repository. This file is public: nothing personal goes here.

## What this is

The OpenTofu provider for kernoid, in Rust with its own implementation of the plugin protocol (version 6). `engine/` is
the protocol and knows nothing of kernoid; `provider/` is the provider; `example/` is the provider the tests run with
the real `tofu`. The README has the layout and the checks, [docs/plan.md](docs/plan.md) what is missing,
[docs/writing-resources.md](docs/writing-resources.md) how a resource is written.

## Rules

- English in code, docs and commits; commits signed off (`git commit -s`). No personal data in tracked files.
- Claims need a source; unverified statements are marked **OPEN**.
- **No secret in plan, state, log or message.** A secret is a write-only attribute (with a `<name>_version` beside it) or
  comes from an ephemeral resource. `Debug` of values shows no content; errors of the decoders name attributes, never
  values; panics are logged by their place alone. `Private` is saved in plain text.
- **Reference sources:** OpenTofu and go-plugin are MPL-2.0. The engine is written from their description
  (`docs/plugin-protocol`, `docs/resource-instance-change-lifecycle.md`); no code of theirs and no generated code comes
  in. Other providers' frameworks are not read for it.
- **Dependencies:** as few as possible, each with its reason in `dependencies.toml`, permissive, exact in `Cargo.lock`,
  at least 14 days old (`scripts/check-age.py`); a fix for a security advisory may be younger. No tonic, no prost: gRPC is `grpc.rs` on `h2`,
  messages are read and written field by field in `protocol.rs` with the field numbers of `tfplugin6.10.proto`.
- kernoid's kit (`kernoid-codec`, `kernoid-crypt`, `kernoid-http`) comes from crates.io. To build against a checkout, put a
  `[patch.crates-io]` into `.cargo/config.toml` – it is ignored by git – and do not commit the `Cargo.lock` it makes.
- A provider's test asserts that `Plugin::problems()` is empty: a schema with mistakes refuses to work.
- What the engine learns gets a case in `example/tests/tofu.rs`: OpenTofu's own checks are the judge of a plan.

- **Resources:** what kernoid would write in another way (case, spaces) is refused by a check, so that the state is what
  was configured. An object is gone only if kernoid says that it "does not exist" (`Failure::is_gone`) – a 404 of a
  service that is switched off is an error. A `POST` goes through `Api::post`, which repeats it with the same
  idempotency key; an answer that is repeated has no secrets. What kernoid keeps when it is destroyed, `cx.warn` says.
- A new resource gets: a line in `main.rs`, `examples/pages/resource_<name>.tf`, its import in `provider/src/tests.rs`,
  its page (`UPDATE_PAGES=1`), and a place in `tests/acceptance/main.tf` with something for `changed`.

## Checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
TOFU=$(command -v tofu) cargo test --workspace --locked
cargo deny check
python3 scripts/licenses.py --check
DATABASE_URL=postgres://… scripts/acceptance.py --kernoid <program>   # an empty database
```

## Good to know

- The host's TLS certificate is self-signed and a CA, which rustls's own verifier refuses for a client; `handshake.rs`
  compares it with the one from the environment instead.
- OpenTofu never warns of deprecated attributes; the engine does while validating.
- `StopProvider` cancels every request in flight and none after it; `ApplyResourceChange` itself is never given up by
  OpenTofu. A resource that waits watches `cx.cancel`.
- Whatever `create` returns as unknown is an error, and OpenTofu refuses a result that contradicts the plan.
