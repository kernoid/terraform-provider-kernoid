# Resource kernoid_credential_type

A digital credential a tenant issues to the wallets of its people, such as an employee's card. What wallets have stays valid until it ends, also when the type is destroyed. `kernoid_credential_issuer` says which wallets get any. The login needs `identity_providers.manage`.

## Example

```hcl
resource "kernoid_credential_type" "example" {
  tenant        = kernoid_tenant.example.id
  name          = "employee"
  title         = "Employee of Example"
  claims        = ["tenant", "name"]
  formats       = ["dc+sd-jwt"]
  lifetime_secs = 90 * 24 * 3600
}
```

## Required

- `claims` (set of string) What it says of a person: some of `tenant`, `name`, `email`, `roles`.
- `formats` (set of string) The formats it is issued in: `dc+sd-jwt`, `mso_mdoc`.
- `lifetime_secs` (number) How many seconds one is valid: from a minute to a year.
- `name` (string) Its name in addresses, such as `employee`. A change replaces the object.
- `title` (string) What wallets show.

## Optional

- `approval` (bool) Whether an administrator approves each request first. Default: `false`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Read-only

- `id` (string) Its id.

## Import

The id is `<tenant>/<id>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_credential_type.example
  id = "…"
}
```
