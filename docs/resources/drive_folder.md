# Resource kernoid_drive_folder

A folder of a drive, made to be shared: its `id` is the `node` of a `kernoid_drive_share`.

From then on it belongs to those who use the drive. When they rename or move it, that is no change here; when they delete it, it is made anew. Destroying the resource leaves the folder and what is in it where it is.

## Example

```hcl
resource "kernoid_drive_folder" "example" {
  tenant = kernoid_tenant.example.id
  drive  = kernoid_drive.example.id
  name   = "Accounts"
}

resource "kernoid_drive_share" "accounts" {
  tenant         = kernoid_tenant.example.id
  drive          = kernoid_drive.example.id
  node           = kernoid_drive_folder.example.id
  principal_kind = "group"
  principal      = kernoid_group.example.id
  rights         = "ranw"
}
```

## Required

- `drive` (string) The id of the drive. A change replaces the object.
- `name` (string) What it is called when it is made. A change replaces the object.

## Optional

- `parent` (string) The id of the folder it is made in. Without it: at the top. A change replaces the object.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Read-only

- `id` (string) Its id.

## Import

The id is `<tenant>/<drive>/<id>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_drive_folder.example
  id = "…"
}
```
