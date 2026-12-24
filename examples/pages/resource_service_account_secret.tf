# SPDX-License-Identifier: MIT
# The key pair of whoever uses the secret: openssl genrsa -out private.pem 3072
variable "public_key" {
  type = string
}

resource "kernoid_service_account_secret" "example" {
  tenant          = kernoid_tenant.example.id
  service_account = kernoid_service_account.example.id
  public_key      = var.public_key
  rotation        = "2027-01"

  lifecycle {
    create_before_destroy = true
  }
}

output "encrypted_secret" {
  value = kernoid_service_account_secret.example.encrypted_secret
}
