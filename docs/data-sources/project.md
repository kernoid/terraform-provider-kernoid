# Data source kernoid_project

A project of a tenant, by its id or its name.

## Example

```hcl
data "kernoid_project" "example" {
  tenant = data.kernoid_tenant.example.id
  name   = "ToDo"
}
```

## Optional

- `id` (string) Its id.
- `name` (string) What it is called.
- `tenant` (string) The id of the tenant. Without it: the provider's `tenant`, else the login's.

## Read-only

- `role_assertion` (bool) Whether tokens say which of its roles a person has.
- `role_check` (bool) Whether only people with one of its roles can log in.
