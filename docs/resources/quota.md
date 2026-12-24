# Resource kernoid_quota

How much a tenant may keep. For `mail` and `files` it is what each account may that has no `kernoid_account_quota`; for `relay` it is what all end-to-end encrypted spaces of the tenant may together. There is one for a tenant and a service; destroying it lifts the bound, kernoid's default.

## Example

```hcl
resource "kernoid_quota" "example" {
  tenant  = kernoid_tenant.example.id
  service = "mail"
  bytes   = 10 * 1024 * 1024 * 1024
}
```

## Required

- `bytes` (number) How many bytes. What is there already stays; more is refused.
- `service` (string) `mail`, `files` or `relay`. A change replaces the object.

## Optional

- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<service>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_quota.example
  id = "…"
}
```
