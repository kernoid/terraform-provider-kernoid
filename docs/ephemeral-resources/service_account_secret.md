# Ephemeral resource kernoid_service_account_secret

A secret of a service account for this run alone: kernoid makes it when the run begins, and it is removed at the end. For what is set up in the same run and logs in to kernoid – another provider, a script. It is in no plan and no state. A secret that has to stay is the resource of the same name.

A service account makes no secrets for itself, so this is not for the one the provider logs in as.

## Example

```hcl
ephemeral "kernoid_service_account_secret" "example" {
  tenant          = kernoid_tenant.example.id
  service_account = kernoid_service_account.example.id
}

# Works as that service account, in the same run.
provider "kernoid" {
  alias         = "reports"
  url           = "https://id.example.org"
  client_id     = ephemeral.kernoid_service_account_secret.example.client_id
  client_secret = ephemeral.kernoid_service_account_secret.example.client_secret
}
```

## Required

- `service_account` (string) The id of the service account.

## Optional

- `lifetime` (number) After how many seconds the secret ends by itself, should the run break off before it is removed. By default 3600, an hour.
- `tenant` (string) The tenant of the service account. Without it: the provider's, else the login's.

## Read-only

- `client_id` (string) The client id to log in with.
- `client_secret` (string, sensitive) The secret.
- `expires_at` (string) When it ends by itself.
