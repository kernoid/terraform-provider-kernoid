# SPDX-License-Identifier: MIT
resource "kernoid_group_membership" "example" {
  tenant  = kernoid_tenant.example.id
  group   = kernoid_group.example.id
  account = kernoid_account.example.id
}
