# Resource kernoid_group_membership

An account in a group. Members added elsewhere are left alone.

## Example

```hcl
resource "kernoid_group_membership" "example" {
  tenant  = kernoid_tenant.example.id
  group   = kernoid_group.example.id
  account = kernoid_account.example.id
}
```

## Required

- `account` (string) The id of the account; a service account can be a member too. A change replaces the object.
- `group` (string) The id of the group. A change replaces the object.

## Optional

- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<group>/<account>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_group_membership.example
  id = "…"
}
```
