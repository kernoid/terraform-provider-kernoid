# Data source kernoid_drive

A drive of a tenant, by its id or its name.

## Example

```hcl
data "kernoid_drive" "example" {
  tenant = data.kernoid_tenant.example.id
  name   = "Editorial"
}
```

## Optional

- `id` (string) Its id.
- `name` (string) What it is called.
- `tenant` (string) The id of the tenant. Without it: the provider's `tenant`, else the login's.

## Read-only

- `active` (bool) Whether it can be used.
- `quota` (number) How many bytes it may hold; null for any.
