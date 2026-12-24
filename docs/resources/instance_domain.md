# Resource kernoid_instance_domain

A further host the instance answers to, besides its main one. That host's DNS and its certificate are the server's matter. The login needs `instance.manage`.

## Example

```hcl
resource "kernoid_instance_domain" "example" {
  domain = "login.example.org"
}
```

## Required

- `domain` (string) The host, such as `login.example.org`. A change replaces the object.

## Import

The id is the host: `<domain>`. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_instance_domain.example
  id = "…"
}
```
