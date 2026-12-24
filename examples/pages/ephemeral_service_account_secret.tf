# SPDX-License-Identifier: MIT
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
