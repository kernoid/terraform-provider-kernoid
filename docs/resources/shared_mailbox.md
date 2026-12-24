# Resource kernoid_shared_mailbox

A mailbox nobody logs in to, such as that of `info@`: who may read it and send from it says `kernoid_mail_share`.

Destroying one deactivates it, and its address stays taken; to take it up again, import it. With `delete_on_destroy` it is deleted for good.

## Example

```hcl
resource "kernoid_shared_mailbox" "example" {
  tenant       = kernoid_tenant.example.id
  address      = "info@${kernoid_domain_verification.example.domain}"
  display_name = "Example"
}
```

## Required

- `address` (string) Its address, on a verified domain of the tenant. A change replaces the object.
- `display_name` (string) The name it writes with.

## Optional

- `active` (bool) Whether it can be used. Default: `true`.
- `delete_on_destroy` (bool) Whether destroying the mailbox – or replacing it – deletes it for good, with all its mail. That cannot be undone. Otherwise it is only deactivated. It takes effect once it has been applied. Default: `false`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Read-only

- `id` (string) Its id.

## Import

The id is `<tenant>/<id>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_shared_mailbox.example
  id = "…"
}
```
