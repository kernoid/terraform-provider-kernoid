# Resource kernoid_registration_policy

Whether people may register with a tenant themselves. There is one for a tenant; destroying it forbids it, kernoid's default.

## Example

```hcl
resource "kernoid_registration_policy" "example" {
  tenant  = kernoid_tenant.example.id
  allowed = true
  domains = [kernoid_domain_verification.example.domain]
}
```

## Required

- `allowed` (bool) Whether they may.

## Optional

- `domains` (set of string) Verified domains of the tenant on which they may choose an address. Default: `[]`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is the tenant's: `<tenant>`. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_registration_policy.example
  id = "…"
}
```
