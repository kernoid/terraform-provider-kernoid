# SPDX-License-Identifier: MIT
resource "kernoid_service_account" "example" {
  tenant = kernoid_tenant.example.id
  name   = "Reports"
}
