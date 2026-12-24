# SPDX-License-Identifier: MIT
data "kernoid_group" "example" {
  tenant = data.kernoid_tenant.example.id
  name   = "Editors"
}
