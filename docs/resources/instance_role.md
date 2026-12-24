# Resource kernoid_instance_role

A role of the instance: a name for permissions over all its tenants, given with `kernoid_instance_role_assignment`. kernoid's own, `instance_admin` and `instance_auditor`, are there without a resource. One that somebody has is not removed. The login needs `instance_roles.manage`.

## Example

```hcl
resource "kernoid_instance_role" "example" {
  name        = "observer"
  permissions = ["instance.read"]
}
```

## Required

- `name` (string) Its name. A change replaces the object.
- `permissions` (set of string) What it allows, such as `instance.read`; the login must have each of them itself.

## Import

The id is the role's name: `<name>`. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_instance_role.example
  id = "…"
}
```
