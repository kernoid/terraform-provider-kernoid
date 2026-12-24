# SPDX-License-Identifier: MIT
resource "kernoid_role_assignment" "example" {
  tenant         = kernoid_tenant.example.id
  role           = kernoid_role.example.name
  principal_kind = "group"
  principal      = kernoid_group.example.id
}
