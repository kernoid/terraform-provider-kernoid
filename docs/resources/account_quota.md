# Resource kernoid_account_quota

How much one account may keep, instead of what `kernoid_quota` says for the accounts of its tenant. A drive has a `quota` of its own. Destroying it lets the tenant's quota hold again.

## Example

```hcl
resource "kernoid_account_quota" "example" {
  tenant  = kernoid_tenant.example.id
  account = kernoid_shared_mailbox.example.id
  service = "mail"
  bytes   = 50 * 1024 * 1024 * 1024
}
```

## Required

- `account` (string) The id of the account, or of a shared mailbox. A change replaces the object.
- `bytes` (number) How many bytes. What is there already stays; more is refused.
- `service` (string) `mail` or `files`. A change replaces the object.

## Optional

- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<account>/<service>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_account_quota.example
  id = "…"
}
```
