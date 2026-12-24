# Data source kernoid_group

A group of a tenant, by its id or its name.

## Example

```hcl
data "kernoid_group" "example" {
  tenant = data.kernoid_tenant.example.id
  name   = "Editors"
}
```

## Optional

- `id` (string) Its id.
- `name` (string) What it is called.
- `tenant` (string) The id of the tenant. Without it: the provider's `tenant`, else the login's.

## Read-only

- `addresses` (set of string) Its addresses.
- `members` (set of string) The ids of its members.
- `members_send_as` (bool) Whether its members may send mail from its addresses.
