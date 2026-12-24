# Resource kernoid_instance

The instance the provider works on. `kernoid bootstrap` made it, so it is imported, never created, and destroying the resource only forgets it. The login needs `instance.manage`.

## Example

```hcl
import {
  to = kernoid_instance.example
  id = data.kernoid_instance.example.id
}

resource "kernoid_instance" "example" {
  name = "Example"
}
```

## Required

- `name` (string) What it is called.

## Optional

- `login_ui_url` (string) The address of a login page of one's own. Without it the built-in one is used.
- `registration_tenant` (string) The tenant people join who register without naming one.

## Read-only

- `domains` (set of string) All hosts it answers to.
- `id` (string) Its id.
- `passkey_rp_id` (string) The domain its passkeys belong to.
- `primary_domain` (string) Its main host; it is changed with `kernoid` on the server: the login of this provider depends on it.

## Import

The id is the object's alone: `<id>`. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_instance.example
  id = "…"
}
```
