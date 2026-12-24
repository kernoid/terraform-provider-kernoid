# Resource kernoid_retention_rule

How long a tenant keeps a kind of data. kernoid itself applies rules for what is in the trash and in the junk; rules for other kinds are for programs, which read and apply them. Destroying a rule keeps the data until someone deletes it. The login needs `privacy.manage`.

## Example

```hcl
resource "kernoid_retention_rule" "example" {
  tenant       = kernoid_tenant.example.id
  kind         = "mail.trash"
  maximum_days = 30
}
```

## Required

- `kind` (string) `mail.trash`, `mail.junk` or `files.trash` – these have a maximum alone –, or a kind of a program. A change replaces the object.

## Optional

- `maximum_days` (number) After how many days it is removed, 1 to 3650.
- `minimum_days` (number) How many days it is kept at least, 1 to 3650.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<kind>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_retention_rule.example
  id = "…"
}
```
