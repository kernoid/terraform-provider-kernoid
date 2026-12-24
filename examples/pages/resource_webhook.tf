# SPDX-License-Identifier: MIT
variable "webhook_secret" {
  type      = string
  sensitive = true
  ephemeral = true
}

resource "kernoid_webhook" "example" {
  tenant         = kernoid_tenant.example.id
  name           = "Staff list"
  url            = "https://staff.example.org/kernoid"
  events         = ["account.added", "account.removed"]
  secret         = var.webhook_secret
  secret_version = 1
}
