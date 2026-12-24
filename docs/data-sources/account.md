# Data source kernoid_account

An account of a tenant, by its id or by its `address`: the login name it is shown with.

## Example

```hcl
data "kernoid_account" "example" {
  tenant  = data.kernoid_tenant.example.id
  address = "ada@example.org"
}
```

## Optional

- `address` (string) Its address, else its username, else its contact address.
- `id` (string) Its id.
- `tenant` (string) The id of the tenant. Without it: the provider's `tenant`, else the login's.

## Read-only

- `active` (bool) Whether one can log in to it.
- `display_name` (string) The person's name.
- `drive` (bool) Whether it is a drive.
- `native` (bool) Whether it has an address of the tenant.
- `service` (bool) Whether it is a service account.
- `shared` (bool) Whether it is a shared mailbox.
