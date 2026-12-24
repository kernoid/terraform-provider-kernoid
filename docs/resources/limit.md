# Resource kernoid_limit

How much the accounts of a tenant may send. Destroying a limit lets the next wider one hold again: that of the tenant's accounts, else the installation's.

The login needs `policies.manage`, and `tenants.manage` for more than the next wider limit allows.

## Example

```hcl
# Each account may write to 500 recipients a day, the one of the newsletter to any number.
resource "kernoid_limit" "example" {
  tenant = kernoid_tenant.example.id
  meter  = "mail.sent"
  scope  = "accounts"
  most   = 500
}

resource "kernoid_limit" "newsletter" {
  tenant = kernoid_tenant.example.id
  meter  = "mail.sent"
  scope  = kernoid_shared_mailbox.example.id
}
```

## Required

- `meter` (string) `mail.sent`: recipients of a day. `mail.recipients_refused`: recipients refused for good in an hour, after which the account cannot send for a while. A change replaces the object.
- `scope` (string) Whose: `tenant` – all of it together –, `accounts` – each account that has none of its own –, or the id of one account. `mail.recipients_refused` has none for `tenant`. A change replaces the object.

## Optional

- `most` (number) At most this many. Without it: no limit.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<meter>/<scope>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_limit.example
  id = "…"
}
```
