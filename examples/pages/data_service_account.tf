# SPDX-License-Identifier: MIT
data "kernoid_service_account" "example" {
  tenant = data.kernoid_tenant.example.id
  name   = "Reports"
}
