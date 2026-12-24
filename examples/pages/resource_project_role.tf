# SPDX-License-Identifier: MIT
resource "kernoid_project_role" "example" {
  tenant       = kernoid_tenant.example.id
  project      = kernoid_project.example.id
  key          = "user"
  display_name = "Has lists"
}
