# Resource kernoid_role

A role of a tenant: a name for permissions, given to accounts and groups with `kernoid_role_assignment`. kernoid's own roles, such as `tenant_admin`, are there without a resource.

## Example

```hcl
resource "kernoid_role" "example" {
  tenant      = kernoid_tenant.example.id
  name        = "helpdesk"
  permissions = ["directory.read", "accounts.manage"]
}
```

## Required

- `name` (string) Its name. A change replaces the object.
- `permissions` (set of string) What it allows, such as `accounts.manage`; the login must have each of them itself.

## Optional

- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<name>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_role.example
  id = "…"
}
```
