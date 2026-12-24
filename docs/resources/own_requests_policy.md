# Resource kernoid_own_requests_policy

What the people of a tenant may ask for themselves about what is kept of them. An export they always may. Requests already made go on. There is one for a tenant; destroying it allows both, kernoid's default.

## Example

```hcl
resource "kernoid_own_requests_policy" "example" {
  tenant  = kernoid_tenant.example.id
  erasure = false
}
```

## Required

- `erasure` (bool) Whether they may have their account and what it keeps erased. Otherwise they ask an administrator.

## Optional

- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is the tenant's: `<tenant>`. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_own_requests_policy.example
  id = "…"
}
```
