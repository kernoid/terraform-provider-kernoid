# SPDX-License-Identifier: MIT
data "kernoid_collection" "calendar" {
  tenant  = kernoid_tenant.example.id
  account = kernoid_account.example.id
  kind    = "calendar"
}

resource "kernoid_collection_share" "example" {
  tenant         = kernoid_tenant.example.id
  account        = kernoid_account.example.id
  collection     = data.kernoid_collection.calendar.id
  principal_kind = "group"
  principal      = kernoid_group.example.id
  level          = "read"

  # Whenever the account changes, OpenTofu reads the data source at the apply alone, and would make the share anew.
  lifecycle {
    ignore_changes = [collection]
  }
}
