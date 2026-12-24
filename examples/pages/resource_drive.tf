# SPDX-License-Identifier: MIT
resource "kernoid_drive" "example" {
  tenant = kernoid_tenant.example.id
  name   = "Editorial"
  quota  = 100 * 1024 * 1024 * 1024
}
