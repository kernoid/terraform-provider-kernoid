# Data source kernoid_identity_provider

An identity provider of a tenant, by its id or its name.

## Example

```hcl
data "kernoid_identity_provider" "example" {
  tenant = data.kernoid_tenant.example.id
  name   = "Log in with the university"
}
```

## Optional

- `id` (string) Its id.
- `name` (string) What it is called.
- `tenant` (string) The id of the tenant. Without it: the provider's `tenant`, else the login's.

## Read-only

- `active` (bool) Whether it can be used.
- `domains` (set of string) Whoever enters an address on one of these is sent to it.
- `instance_wide` (bool) Whether all tenants of the instance use it.
- `issuer` (string) The issuer's address, or the entity id of SAML.
- `redirect_uri` (string) What to register at the provider.
