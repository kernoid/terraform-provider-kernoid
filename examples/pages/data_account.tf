# SPDX-License-Identifier: MIT
data "kernoid_account" "example" {
  tenant  = data.kernoid_tenant.example.id
  address = "ada@example.org"
}
