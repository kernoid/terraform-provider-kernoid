# Resource kernoid_project_grant

Lets another tenant of the instance give roles of a project to its own accounts and groups, so that they can use the project's applications.

## Example

```hcl
variable "other_tenant" {
  type = string
}

resource "kernoid_project_grant" "example" {
  tenant         = kernoid_tenant.example.id
  project        = kernoid_project.example.id
  granted_tenant = var.other_tenant
  roles          = [kernoid_project_role.example.key]
}
```

## Required

- `granted_tenant` (string) The id of the other tenant. A change replaces the object.
- `project` (string) The id of the project. A change replaces the object.
- `roles` (set of string) The keys of the roles it may give. A role taken away here is taken from everyone there.

## Optional

- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<project>/<granted_tenant>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_project_grant.example
  id = "…"
}
```
