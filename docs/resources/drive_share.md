# Resource kernoid_drive_share

What an account or a group may do in a drive, or in one of its folders.

## Example

```hcl
resource "kernoid_drive_share" "example" {
  tenant         = kernoid_tenant.example.id
  drive          = kernoid_drive.example.id
  principal_kind = "group"
  principal      = kernoid_group.example.id
  rights         = "ranw"
}
```

## Required

- `drive` (string) The id of the drive. A change replaces the object.
- `principal` (string) The id of the account or the group. A change replaces the object.
- `principal_kind` (string) Who gets it: `account` (a service account too) or `group`. A change replaces the object.
- `rights` (string) Letters of `randws`, in this order: **r**ead, **a**dd, re**n**ame and move, **d**elete, **w**rite content, **s**hare further.

## Optional

- `node` (string) The id of a folder of the drive. Without it the whole drive is shared. A change replaces the object.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<drive>/<principal_kind>/<principal>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. A share of a folder has `#<node>` after it.

```hcl
import {
  to = kernoid_drive_share.example
  id = "…"
}
```
