# Resource kernoid_privacy_periods

The periods of requests about what is kept of a person. They count for what is asked from now on. There is one for a tenant; destroying it sets kernoid's defaults.

## Example

```hcl
resource "kernoid_privacy_periods" "example" {
  tenant          = kernoid_tenant.example.id
  export_due_days = 30
  erase_due_days  = 30
  grace_days      = 7
}
```

## Optional

- `erase_due_days` (number) Within how many days an erasure is to be done. Without it there is no due date.
- `export_due_days` (number) Within how many days an export is to be done. Without it there is no due date.
- `grace_days` (number) How many days an erasure can be withdrawn. With 0 it begins at once. Default: `14`.
- `link_days` (number) How many days the archive of an export can be fetched. Default: `7`.
- `release_due_days` (number) Within how many days the end of a restriction is to be done. Without it there is no due date.
- `restrict_due_days` (number) Within how many days a restriction is to be done. Without it there is no due date.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.
- `warn_days` (number) How many days before its due date a request counts as due soon. Default: `3`.

## Import

The id is the tenant's: `<tenant>`. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_privacy_periods.example
  id = "…"
}
```
