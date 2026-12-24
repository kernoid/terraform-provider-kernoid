# SPDX-License-Identifier: MIT
resource "kernoid_hold" "example" {
  tenant  = kernoid_tenant.example.id
  account = kernoid_account.example.id
  reason  = "Case 2027-12"
  end     = "2028-12-31T00:00:00Z"
}
