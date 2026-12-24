# Resource kernoid_project_authorization

A role of a project for an account or a group. The project is the tenant's own, or one granted to it with this role (`kernoid_project_grant`).

## Example

```hcl
resource "kernoid_project_authorization" "example" {
  tenant         = kernoid_tenant.example.id
  project        = kernoid_project.example.id
  role           = kernoid_project_role.example.key
  principal_kind = "group"
  principal      = kernoid_group.example.id
}
```

## Required

- `principal` (string) The id of the account or the group. A change replaces the object.
- `principal_kind` (string) Who gets it: `account` (a service account too) or `group`. A change replaces the object.
- `project` (string) The id of the project. A change replaces the object.
- `role` (string) The key of the role. A change replaces the object.

## Optional

- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<project>/<role>/<principal_kind>/<principal>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_project_authorization.example
  id = "…"
}
```
