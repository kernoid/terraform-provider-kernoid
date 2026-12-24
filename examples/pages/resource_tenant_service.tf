# SPDX-License-Identifier: MIT
# This tenant has no mail.
resource "kernoid_tenant_service" "example" {
  tenant  = kernoid_tenant.example.id
  service = "mail"
  enabled = false
}
