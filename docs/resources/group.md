# Resource kernoid_group

A group of accounts. Roles and shares can be given to it; an address makes it a mailing list. Its members are `kernoid_group_membership`. A group that has roles is not removed: destroy those first, which happens by itself when they refer to the group.

## Example

```hcl
resource "kernoid_group" "example" {
  tenant    = kernoid_tenant.example.id
  name      = "Editors"
  addresses = ["editors@${kernoid_domain_verification.example.domain}"]
}
```

## Required

- `name` (string) What it is called.

## Optional

- `addresses` (set of string) Its addresses, on verified domains of the tenant. Mail to them goes to all members. Default: `[]`.
- `members_send_as` (bool) Whether its members may send mail from the addresses of the group. Default: `false`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Read-only

- `id` (string) Its id.

## Import

The id is `<tenant>/<id>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_group.example
  id = "…"
}
```
