# Resource kernoid_service_policy

Which new accounts of a tenant get a service. There is one for a tenant and a service; destroying it sets kernoid's defaults: mail for accounts with an address of the tenant, calendars with mail, files for none.

A rule for `calendars` other than `with_mail` makes them a service apart: from then on an account gets and loses `mail` without them.

## Example

```hcl
# Everybody gets files, once an administrator has approved it.
resource "kernoid_service_policy" "example" {
  tenant   = kernoid_tenant.example.id
  service  = "files"
  assign   = "all"
  approval = true
}
```

## Required

- `assign` (string) Who gets it when the account is made: `none`, `native` – accounts with an address of the tenant –, or `all`. Only for `calendars`: `with_mail`, which gives them to whoever has mail, now and later.
- `service` (string) `mail`, `calendars` or `files`. A change replaces the object.

## Optional

- `approval` (bool) New accounts get it only as requested, until an administrator grants it. Default: `false`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<service>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_service_policy.example
  id = "…"
}
```
