# Resource kernoid_instance_role_assignment

An instance role for an account or a group of any tenant of the instance. kernoid does not take the last `instance_admin` from anybody. The login needs `instance_roles.manage`.

## Example

```hcl
resource "kernoid_instance_role_assignment" "example" {
  role           = kernoid_instance_role.example.name
  principal_kind = "group"
  principal      = kernoid_group.example.id
}
```

## Required

- `principal` (string) The id of the account or the group. A change replaces the object.
- `principal_kind` (string) Who gets it: `account` (a service account too) or `group`. A change replaces the object.
- `role` (string) The name of the role: of a `kernoid_instance_role`, or `instance_admin` or `instance_auditor`. A change replaces the object.

## Import

The id is `<role>/<principal_kind>/<principal>`. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_instance_role_assignment.example
  id = "…"
}
```
