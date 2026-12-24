# SPDX-License-Identifier: MIT
data "kernoid_collection" "example" {
  tenant  = kernoid_tenant.example.id
  account = kernoid_account.example.id
  kind    = "addressbook"
}
