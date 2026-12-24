# SPDX-License-Identifier: MIT
variable "password" {
  type      = string
  sensitive = true
  ephemeral = true
}

resource "kernoid_account" "example" {
  tenant           = kernoid_tenant.example.id
  address          = "ada@${kernoid_domain_verification.example.domain}"
  display_name     = "Ada"
  aliases          = ["lovelace@example.org"]
  services         = ["mail", "files"]
  password         = var.password
  password_version = 1
}
