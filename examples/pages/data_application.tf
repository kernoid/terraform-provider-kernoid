# SPDX-License-Identifier: MIT
data "kernoid_application" "example" {
  tenant = data.kernoid_tenant.example.id
  name   = "ToDo"
}
