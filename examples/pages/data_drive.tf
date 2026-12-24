# SPDX-License-Identifier: MIT
data "kernoid_drive" "example" {
  tenant = data.kernoid_tenant.example.id
  name   = "Editorial"
}
