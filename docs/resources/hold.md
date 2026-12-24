# Resource kernoid_hold

Keeps what is there from being erased – all of an account, or a kind of data in the whole tenant –, whatever a rule of retention or a request says. An account or a tenant with a hold is not deleted. Destroying the hold lifts it, and erasures that waited for it go on. The login needs `privacy.manage`.

## Example

```hcl
resource "kernoid_hold" "example" {
  tenant  = kernoid_tenant.example.id
  account = kernoid_account.example.id
  reason  = "Case 2027-12"
  end     = "2028-12-31T00:00:00Z"
}
```

## Required

- `reason` (string) Why. It is recorded. A change replaces the object.

## Optional

- `account` (string) The id of the account whose data is held. A change replaces the object.
- `end` (string) When it ends by itself, such as `2027-01-31T00:00:00Z`. Without it, when it is destroyed. A change replaces the object.
- `kind` (string) Or the kind of data that is held, such as `mail`. A change replaces the object.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Read-only

- `id` (string) Its id.

## Import

The id is `<tenant>/<id>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_hold.example
  id = "…"
}
```
