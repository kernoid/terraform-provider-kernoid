# Resource kernoid_tenant

A tenant: an organization with its own accounts, domains and rules. The login needs `tenants.manage`, which the instance role `instance_admin` has.

Destroying one deactivates it: nobody of it can log in, and what it has stays. With `delete_on_destroy` it is deleted for good. If the configuration made its last administrator, apply `active = false` before: kernoid takes the last `tenant_admin` of an active tenant from nobody.

## Example

```hcl
resource "kernoid_tenant" "example" {
  name = "Example"
}
```

## Required

- `name` (string) What it is called.

## Optional

- `active` (bool) Whether its people can log in. Default: `true`.
- `delete_content` (bool) Whether `delete_on_destroy` also deletes a tenant that still has active accounts, drives or projects, with all their mail and files. Otherwise kernoid refuses that. Accounts that are deactivated go with the tenant in any case. It takes effect once it has been applied. Default: `false`.
- `delete_on_destroy` (bool) Whether destroying the tenant – or replacing it – deletes it for good, with all it has. That cannot be undone. Otherwise it is only deactivated. It takes effect once it has been applied. Default: `false`.

## Read-only

- `id` (string) Its id.

## Import

The id is the object's alone: `<id>`. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_tenant.example
  id = "…"
}
```
