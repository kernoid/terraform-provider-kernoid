# Data source kernoid_domain

A domain of a tenant.

## Example

```hcl
data "kernoid_domain" "example" {
  tenant = data.kernoid_tenant.example.id
  domain = "example.org"
}
```

## Required

- `domain` (string) Its name.

## Optional

- `tenant` (string) The id of the tenant. Without it: the provider's `tenant`, else the login's.

## Read-only

- `verified` (bool) Whether kernoid has verified it.
