# Resource kernoid_account

The account of a person: with an `address` on a verified domain of the tenant, or without one and an `email` or a `username` instead.

Destroying one deactivates it: nobody can log in to it, its address stays taken, its content stays. To take such an account up again, import it. With `delete_on_destroy` it is deleted for good.

## Example

```hcl
variable "password" {
  type      = string
  sensitive = true
  ephemeral = true
}

resource "kernoid_account" "example" {
  tenant           = kernoid_tenant.example.id
  address          = "ada@${kernoid_domain_verification.example.domain}"
  display_name     = "Ada"
  aliases          = ["lovelace@example.org"]
  services         = ["mail", "files"]
  password         = var.password
  password_version = 1
}
```

## Required

- `display_name` (string) The person's name.

## Optional

- `active` (bool) Whether one can log in to it. Default: `true`.
- `address` (string) The address, which is the login name too. When it changes, the former one becomes an alias – unless `aliases` says otherwise.
- `aliases` (set of string) Its further addresses, all of them. Without this they are not managed here.
- `delete_on_destroy` (bool) Whether destroying the account – or replacing it – deletes it for good, with its mail, its files and whatever else it kept. That cannot be undone. Otherwise it is only deactivated. It takes effect once it has been applied. Default: `false`.
- `email` (string) A contact address on any domain. Without this it is not managed here. When the person confirms it themselves, that is no change.
- `email_verified` (bool) Vouches that `email` is the person's. Otherwise they confirm it themselves; until then it logs in nobody. Default: `false`.
- `password` (string, write-only) The password, best from an ephemeral resource. Without one the person needs another way in.
- `password_version` (number) Any number; `password` is set again when it changes, since nobody can see that otherwise.
- `services` (set of string) The services it has, all of them: `mail`, `calendars`, `files`. Without this the tenant's rules decide (`kernoid_service_policy`). As long as the rule for `calendars` is `with_mail`, kernoid's default, they come and go with `mail`, and it does not matter whether they are named beside it. Where the configuration sets that rule, let the account depend on it (`depends_on`).
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.
- `username` (string) A name to log in with, if the tenant allows it (`kernoid_login_policy`). Without this it is not managed here.

## Read-only

- `id` (string) Its id.
- `login` (string) The name it is shown with: the address, else the username, else the contact address.

## Import

The id is `<tenant>/<id>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_account.example
  id = "…"
}
```
