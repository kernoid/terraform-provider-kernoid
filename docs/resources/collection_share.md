# Resource kernoid_collection_share

What an account or a group may do with a calendar, a list of tasks or an address book of an account. The data source `kernoid_collection` finds its id. What the person shares themselves is left alone.

## Example

```hcl
data "kernoid_collection" "calendar" {
  tenant  = kernoid_tenant.example.id
  account = kernoid_account.example.id
  kind    = "calendar"
}

resource "kernoid_collection_share" "example" {
  tenant         = kernoid_tenant.example.id
  account        = kernoid_account.example.id
  collection     = data.kernoid_collection.calendar.id
  principal_kind = "group"
  principal      = kernoid_group.example.id
  level          = "read"

  # Whenever the account changes, OpenTofu reads the data source at the apply alone, and would make the share anew.
  lifecycle {
    ignore_changes = [collection]
  }
}
```

## Required

- `account` (string) The id of the account it belongs to. A change replaces the object.
- `collection` (string) The id of the calendar, the list of tasks or the address book. A change replaces the object.
- `level` (string) `freebusy` – only when it is taken –, `read`, `rsvp` – and answer invitations –, `write`, or `admin` – and share it. Each includes the ones before.
- `principal` (string) The id of the account or the group. A change replaces the object.
- `principal_kind` (string) Who gets it: `account` (a service account too) or `group`. A change replaces the object.

## Optional

- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<account>/<collection>/<principal_kind>/<principal>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_collection_share.example
  id = "…"
}
```
