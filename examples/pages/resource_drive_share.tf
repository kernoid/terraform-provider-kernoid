# SPDX-License-Identifier: MIT
resource "kernoid_drive_share" "example" {
  tenant         = kernoid_tenant.example.id
  drive          = kernoid_drive.example.id
  principal_kind = "group"
  principal      = kernoid_group.example.id
  rights         = "ranw"
}
