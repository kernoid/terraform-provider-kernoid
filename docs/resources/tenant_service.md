# Resource kernoid_tenant_service

Whether a tenant has one of the services the installation runs. What its accounts keep there stays while it is off. The login needs `instance.manage`. Destroying it switches the service on, kernoid's default.

## Example

```hcl
# This tenant has no mail.
resource "kernoid_tenant_service" "example" {
  tenant  = kernoid_tenant.example.id
  service = "mail"
  enabled = false
}
```

## Required

- `enabled` (bool) Whether the tenant has it.
- `service` (string) `mail`, `calendars`, `files` or `relay`. A change replaces the object.

## Optional

- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<service>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_tenant_service.example
  id = "…"
}
```
