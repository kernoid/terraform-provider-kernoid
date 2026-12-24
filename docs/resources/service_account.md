# Resource kernoid_service_account

The account of a program. It gets its rights like any account: with `kernoid_role_assignment`, `kernoid_group_membership` or `kernoid_project_authorization`. It logs in with a `kernoid_service_account_secret`.

Destroying one deactivates it: its secrets no longer log in. With `delete_on_destroy` it is deleted for good.

## Example

```hcl
resource "kernoid_service_account" "example" {
  tenant = kernoid_tenant.example.id
  name   = "Reports"
}
```

## Required

- `name` (string) What it is called.

## Optional

- `active` (bool) Whether it can log in. Default: `true`.
- `delete_on_destroy` (bool) Whether destroying the service account – or replacing it – deletes it for good, with whatever it kept. That cannot be undone. Otherwise it is only deactivated. It takes effect once it has been applied. Default: `false`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Read-only

- `id` (string) Its id.

## Import

The id is `<tenant>/<id>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_service_account.example
  id = "…"
}
```
