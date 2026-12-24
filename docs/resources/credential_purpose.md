# Resource kernoid_credential_purpose

What a tenant asks wallets for: to log in with a credential, or to check something. The login needs `identity_providers.manage`.

## Example

```hcl
resource "kernoid_credential_purpose" "example" {
  tenant = kernoid_tenant.example.id
  name   = "Log in with your identity card"
  use    = "login"
  trust  = [kernoid_credential_trust.example.id]
  query = jsonencode({
    credentials = [{
      id     = "card"
      format = "dc+sd-jwt"
      meta   = { vct_values = ["urn:example:identity:1"] }
      claims = [{ path = ["personal_number"] }]
    }]
  })
}
```

## Required

- `name` (string) What people see that it is for.
- `query` (string) Which credentials and claims are asked for: a DCQL query (OpenID4VP, 6), as JSON.
- `trust` (set of string) The ids of the `kernoid_credential_trust` whose credentials it takes.
- `use` (string) `login`, or `check` – a program asks and gets the claims.

## Optional

- `registrar_dataset` (string) What is registered about the tenant, as JSON, if anything.
- `registration_certificate` (string) The registration certificate wallets are shown, if the tenant has one.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Read-only

- `id` (string) Its id.

## Import

The id is `<tenant>/<id>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_credential_purpose.example
  id = "…"
}
```
