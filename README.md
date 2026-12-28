<!-- SPDX-License-Identifier: MIT -->
# The OpenTofu provider for kernoid

Sets up a [kernoid](https://github.com/kernoid/kernoid) instance declaratively with [OpenTofu](https://opentofu.org).
Written in Rust, including the plugin protocol. A [falkOSS](https://falkoss.org) project, MIT.

**Status:** 0.12.0, with the number of the kernoid it is made with; before 1.0, a minor version may change resources, and
the [changelog](CHANGELOG.md) says how. The provider has resources for everything of an instance that is set up rather
than used – tenants, accounts, roles, applications, shared mailboxes, drives, policies, limits, webhooks, trust in
wallets ([docs/index.md](docs/index.md)). It needs kernoid 0.10 and OpenTofu 1.11, or later, and is tested with kernoid 0.12.0 and
OpenTofu 1.13.1.

```hcl
terraform {
  required_providers {
    kernoid = { source = "kernoid/kernoid" }
  }
}

provider "kernoid" {
  url = "https://id.example.org" # or KERNOID_URL; the login from KERNOID_CLIENT_ID and KERNOID_CLIENT_SECRET
}

resource "kernoid_tenant" "example" {
  name = "Example"
}
```

[examples/todo](examples/todo/main.tf) sets up an organization with a ToDo application,
[examples/installation](examples/installation/main.tf) a whole small installation.

## What is here

| Folder | What it is |
|---|---|
| `engine/` | `kernoid-tofu`: writing OpenTofu providers in Rust – handshake, TLS, gRPC, MessagePack, schemas, the rules of a plan. It knows nothing of kernoid. |
| `provider/` | `terraform-provider-kernoid`, the provider. |
| `example/` | A provider that keeps notes as files. It uses everything the engine has, is what the tests run with the real `tofu`, and is never released. |
| `examples/` | `todo/` and `installation/`, whole setups, and `pages/`, the examples of the provider's pages: one valid configuration together. |
| `tests/acceptance/` | One of every resource, for `scripts/acceptance.py`. |
| `docs/` | [Writing a resource](docs/writing-resources.md), [releasing](docs/releasing.md), [the plan](docs/plan.md), and the provider's pages in the registry: [docs/index.md](docs/index.md), `resources/`, `data-sources/`, `ephemeral-resources/`. |

## Building and testing

Rust as in `rust-toolchain.toml` and a C compiler (for AWS-LC); the tests want `tofu` 1.13.

```sh
cargo build --release -p terraform-provider-kernoid
TOFU=$(command -v tofu) cargo test --workspace   # without TOFU and without tofu in PATH those tests are skipped
```

`docs/index.md` and the pages of the resources are made from the schemas, `provider/index.md` and `examples/pages/`; a
test compares them. After a change: `UPDATE_PAGES=1 cargo test -p terraform-provider-kernoid`.

The provider against a real kernoid – a program built from its repository, 0.10 or later – with an empty PostgreSQL
database, Python 3.11 and openssl:

```sh
cargo build -p terraform-provider-kernoid
DATABASE_URL=postgres://… scripts/acceptance.py --kernoid /path/to/kernoid
```

To use a build of your own, name its folder in OpenTofu's configuration (`~/.tofurc`); `tofu init` is not needed then:

```hcl
provider_installation {
  dev_overrides { "kernoid/kernoid" = "/path/to/target/release" }
  direct {}
}
```

For a debugger, start the provider with `--attach` and give `tofu` the variable it prints. `TF_LOG=DEBUG` shows the
provider's log; it never contains values.

## Contributing

Commits are signed off (`git commit -s`, [DCO](https://developercertificate.org)). [CLAUDE.md](CLAUDE.md) has the rules.
Security issues go through GitHub's private vulnerability reporting, not into an issue.

## Licence

[MIT](LICENSE); the text in `docs/` is [CC BY 4.0](LICENSES/CC-BY-4.0.txt). The engine was written from the description
of the protocol in OpenTofu and of the handshake in HashiCorp's go-plugin; both are MPL-2.0, and no file of theirs, nor
code generated from one, is part of this repository.
