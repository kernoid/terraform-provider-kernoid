# SPDX-License-Identifier: MIT
resource "kernoid_role" "example" {
  tenant      = kernoid_tenant.example.id
  name        = "helpdesk"
  permissions = ["directory.read", "accounts.manage"]
}
