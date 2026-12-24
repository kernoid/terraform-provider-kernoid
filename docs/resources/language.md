# Resource kernoid_language

The language of the emails kernoid writes – invitations, notices – to accounts of a tenant that have chosen none. There is one for a tenant; destroying it sets English, kernoid's default.

## Example

```hcl
resource "kernoid_language" "example" {
  tenant   = kernoid_tenant.example.id
  language = "de"
}
```

## Required

- `language` (string) `en` or `de`.

## Optional

- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is the tenant's: `<tenant>`. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_language.example
  id = "…"
}
```
