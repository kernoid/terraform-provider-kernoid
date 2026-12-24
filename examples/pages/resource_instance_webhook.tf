# SPDX-License-Identifier: MIT
resource "kernoid_instance_webhook" "example" {
  name           = "Watch"
  url            = "https://watch.example.org/kernoid"
  events         = ["tenant.added", "tenant.removed"]
  secret         = var.webhook_secret
  secret_version = 1
}
