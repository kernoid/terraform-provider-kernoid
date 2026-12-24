# SPDX-License-Identifier: MIT
resource "kernoid_project" "example" {
  tenant         = kernoid_tenant.example.id
  name           = "ToDo"
  role_assertion = true
  role_check     = true
}
