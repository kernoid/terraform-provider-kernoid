# SPDX-License-Identifier: MIT
resource "kernoid_retention_rule" "example" {
  tenant       = kernoid_tenant.example.id
  kind         = "mail.trash"
  maximum_days = 30
}
