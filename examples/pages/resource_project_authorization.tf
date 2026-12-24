# SPDX-License-Identifier: MIT
resource "kernoid_project_authorization" "example" {
  tenant         = kernoid_tenant.example.id
  project        = kernoid_project.example.id
  role           = kernoid_project_role.example.key
  principal_kind = "group"
  principal      = kernoid_group.example.id
}
