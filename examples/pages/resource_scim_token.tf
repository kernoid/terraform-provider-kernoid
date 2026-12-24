# SPDX-License-Identifier: MIT
# The key pair of whoever sets up the directory: openssl genrsa -out private.pem 3072
variable "directory_public_key" {
  type = string
}

resource "kernoid_scim_token" "example" {
  tenant     = kernoid_tenant.example.id
  name       = "Directory"
  public_key = var.directory_public_key
}

output "scim_endpoint" {
  value = kernoid_scim_token.example.endpoint
}

output "scim_token" {
  value = kernoid_scim_token.example.encrypted_token
}
