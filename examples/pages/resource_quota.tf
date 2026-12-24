# SPDX-License-Identifier: MIT
resource "kernoid_quota" "example" {
  tenant  = kernoid_tenant.example.id
  service = "mail"
  bytes   = 10 * 1024 * 1024 * 1024
}
