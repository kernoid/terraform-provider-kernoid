# SPDX-License-Identifier: MIT
resource "kernoid_instance_role_assignment" "example" {
  role           = kernoid_instance_role.example.name
  principal_kind = "group"
  principal      = kernoid_group.example.id
}
