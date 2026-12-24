# Data source kernoid_collection

A calendar, a list of tasks or an address book of an account, for a `kernoid_collection_share`: the one called `name`, or without it the one new entries go into. The login needs `accounts.manage`.

## Example

```hcl
data "kernoid_collection" "example" {
  tenant  = kernoid_tenant.example.id
  account = kernoid_account.example.id
  kind    = "addressbook"
}
```

## Required

- `account` (string) The id of the account it belongs to.
- `kind` (string) `calendar`, `tasks` or `addressbook`.

## Optional

- `name` (string) What it is called.
- `tenant` (string) The id of the tenant. Without it: the provider's `tenant`, else the login's.

## Read-only

- `id` (string) Its id.
