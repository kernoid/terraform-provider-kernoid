# Resource kernoid_project

A project of a tenant: applications that belong together, and the roles they know. Destroying it removes its applications too.

## Example

```hcl
resource "kernoid_project" "example" {
  tenant         = kernoid_tenant.example.id
  name           = "ToDo"
  role_assertion = true
  role_check     = true
}
```

## Required

- `name` (string) What it is called.

## Optional

- `role_assertion` (bool) Whether tokens for its applications say which of its roles a person has. Default: `false`.
- `role_check` (bool) Whether only people with one of its roles can log in to its applications. Default: `false`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Read-only

- `id` (string) Its id.

## Import

The id is `<tenant>/<id>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_project.example
  id = "…"
}
```
