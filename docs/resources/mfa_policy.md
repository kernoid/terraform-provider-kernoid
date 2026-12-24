# Resource kernoid_mfa_policy

Whether the accounts of a tenant need a second factor. There is one for a tenant; destroying it sets kernoid's defaults.

## Example

```hcl
resource "kernoid_mfa_policy" "example" {
  tenant         = kernoid_tenant.example.id
  mfa_required   = true
  mfa_grace_days = 14
}
```

## Required

- `mfa_required` (bool) Whether a login needs a second factor.

## Optional

- `mfa_grace_days` (number) How many days an account may log in without one before it is needed, at most 365. Default: `0`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is the tenant's: `<tenant>`. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_mfa_policy.example
  id = "…"
}
```
