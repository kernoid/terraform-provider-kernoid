# SPDX-License-Identifier: MIT
resource "kernoid_drive_folder" "example" {
  tenant = kernoid_tenant.example.id
  drive  = kernoid_drive.example.id
  name   = "Accounts"
}

resource "kernoid_drive_share" "accounts" {
  tenant         = kernoid_tenant.example.id
  drive          = kernoid_drive.example.id
  node           = kernoid_drive_folder.example.id
  principal_kind = "group"
  principal      = kernoid_group.example.id
  rights         = "ranw"
}
