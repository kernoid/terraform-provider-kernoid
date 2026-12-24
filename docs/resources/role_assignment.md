# Resource kernoid_role_assignment

A role of a tenant for an account or a group.

kernoid leaves no tenant without a `tenant_admin`. To replace the last one, use `create_before_destroy`; to destroy the whole tenant, deactivate it first (`active = false` of `kernoid_tenant`) – its last administrator then stays with it.

## Example

```hcl
resource "kernoid_role_assignment" "example" {
  tenant         = kernoid_tenant.example.id
  role           = kernoid_role.example.name
  principal_kind = "group"
  principal      = kernoid_group.example.id
}
```

## Required

- `principal` (string) The id of the account or the group. A change replaces the object.
- `principal_kind` (string) Who gets it: `account` (a service account too) or `group`. A change replaces the object.
- `role` (string) The name of the role: of a `kernoid_role`, or one of kernoid's own such as `tenant_admin`. A change replaces the object.

## Optional

- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<role>/<principal_kind>/<principal>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_role_assignment.example
  id = "…"
}
```
