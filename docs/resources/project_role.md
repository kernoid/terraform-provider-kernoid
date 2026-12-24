# Resource kernoid_project_role

A role of a project: what its applications tell people apart by.

## Example

```hcl
resource "kernoid_project_role" "example" {
  tenant       = kernoid_tenant.example.id
  project      = kernoid_project.example.id
  key          = "user"
  display_name = "Has lists"
}
```

## Required

- `display_name` (string) Its name for people.
- `key` (string) Its name in tokens. A change replaces the object.
- `project` (string) The id of the project. A change replaces the object.

## Optional

- `group` (string) A heading under which roles are listed together.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<project>/<key>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_project_role.example
  id = "…"
}
```
