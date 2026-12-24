# Resource kernoid_tenant_module

Whether a tenant uses one of kernoid's modules, such as `jitsi` or `clamav`. The configuration of the server says which there are. Destroying it switches the module off for the tenant, kernoid's default.

## Example

```hcl
resource "kernoid_tenant_module" "example" {
  tenant = kernoid_tenant.example.id
  module = "jitsi"
}
```

## Required

- `module` (string) The name of the module. A change replaces the object.

## Optional

- `enabled` (bool) Whether the tenant uses it. Default: `true`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<module>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_tenant_module.example
  id = "…"
}
```
