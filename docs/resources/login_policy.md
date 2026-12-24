# Resource kernoid_login_policy

What the accounts of a tenant log in with. There is one for a tenant; destroying it sets kernoid's defaults.

## Example

```hcl
resource "kernoid_login_policy" "example" {
  tenant         = kernoid_tenant.example.id
  usernames      = true
  password_reset = true
}
```

## Optional

- `email_login` (bool) A verified contact address logs in as well. Default: `true`.
- `password_reset` (bool) Who forgot the password may have a link sent to the contact address. Default: `false`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.
- `usernames` (bool) Accounts may have usernames to log in with. Default: `false`.

## Import

The id is the tenant's: `<tenant>`. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_login_policy.example
  id = "…"
}
```
