# Data source kernoid_application

An application of a tenant, by its id – the client id – or its name.

## Example

```hcl
data "kernoid_application" "example" {
  tenant = data.kernoid_tenant.example.id
  name   = "ToDo"
}
```

## Optional

- `id` (string) Its id.
- `name` (string) What it is called.
- `tenant` (string) The id of the tenant. Without it: the provider's `tenant`, else the login's.

## Read-only

- `active` (bool) Whether it can be used.
- `kind` (string) `confidential` or `public`.
- `mfa_required` (bool) Whether a login to it needs a second factor.
- `post_logout_redirect_uris` (set of string) Where they may be sent back to after a logout.
- `project` (string) The id of its project.
- `redirect_uris` (set of string) Where people may be sent back to after the login.
