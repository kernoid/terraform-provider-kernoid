# Resource kernoid_drive

A drive: files that belong to the tenant and not to a person. Who may use it says `kernoid_drive_share`.

## Example

```hcl
resource "kernoid_drive" "example" {
  tenant = kernoid_tenant.example.id
  name   = "Editorial"
  quota  = 100 * 1024 * 1024 * 1024
}
```

## Required

- `name` (string) What it is called.

## Optional

- `active` (bool) Whether it can be used. Default: `true`.
- `delete_content` (bool) Whether destroying the drive deletes the files in it. Otherwise only an empty drive is destroyed. It takes effect once it has been applied. Default: `false`.
- `quota` (number) How many bytes it may hold. Without it, any.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Read-only

- `id` (string) Its id.

## Import

The id is `<tenant>/<id>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_drive.example
  id = "…"
}
```
