# SPDX-License-Identifier: MIT
data "kernoid_project" "example" {
  tenant = data.kernoid_tenant.example.id
  name   = "ToDo"
}
