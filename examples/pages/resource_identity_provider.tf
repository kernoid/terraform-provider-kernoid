# SPDX-License-Identifier: MIT
variable "provider_secret" {
  type      = string
  sensitive = true
  ephemeral = true
}

resource "kernoid_identity_provider" "example" {
  tenant                = kernoid_tenant.example.id
  name                  = "Log in with the university"
  issuer                = "https://login.university.example"
  client_id             = "kernoid"
  client_secret         = var.provider_secret
  client_secret_version = 1
  auto_create           = true
}

# To be registered at the provider.
output "redirect_uri" {
  value = kernoid_identity_provider.example.redirect_uri
}
