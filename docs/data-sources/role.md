# Data source kernoid_role

A role of a tenant, one of kernoid's own too.

## Example

```hcl
data "kernoid_role" "example" {
  tenant = data.kernoid_tenant.example.id
  name   = "tenant_admin"
}
```

## Required

- `name` (string) Its name.

## Optional

- `tenant` (string) The id of the tenant. Without it: the provider's `tenant`, else the login's.

## Read-only

- `builtin` (bool) Whether it is one of kernoid's own.
- `permissions` (set of string) What it allows.
