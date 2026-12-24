# Resource kernoid_encryption_policy

What the accounts of a tenant may encrypt end to end. `forbidden` does not touch what is encrypted already. There is one for a tenant; destroying it allows everything and requires nothing, kernoid's default.

## Example

```hcl
resource "kernoid_encryption_policy" "example" {
  tenant = kernoid_tenant.example.id
  mail   = "allowed"
  vaults = "required"
}
```

## Optional

- `collections` (string) End-to-end encryption of calendars and address books: `allowed`, `required` or `forbidden`. Default: `"allowed"`.
- `mail` (string) End-to-end encryption of mail: `allowed`, `required` or `forbidden`. Default: `"allowed"`.
- `recovery` (bool) Whether the key of every account has to be recoverable with the tenant's recovery key. An administrator makes that key before, in the administration of the web app, which keeps its secret half from kernoid. Default: `false`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.
- `vaults` (string) End-to-end encryption of folders: `allowed`, `required` or `forbidden`. Default: `"allowed"`.

## Import

The id is the tenant's: `<tenant>`. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_encryption_policy.example
  id = "…"
}
```
