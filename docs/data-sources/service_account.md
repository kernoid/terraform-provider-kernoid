# Data source kernoid_service_account

A service account of a tenant, by its id or its name.

## Example

```hcl
data "kernoid_service_account" "example" {
  tenant = data.kernoid_tenant.example.id
  name   = "Reports"
}
```

## Optional

- `id` (string) Its id.
- `name` (string) What it is called.
- `tenant` (string) The id of the tenant. Without it: the provider's `tenant`, else the login's.

## Read-only

- `active` (bool) Whether it can log in.
