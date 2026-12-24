# SPDX-License-Identifier: MIT
resource "kernoid_encryption_policy" "example" {
  tenant = kernoid_tenant.example.id
  mail   = "allowed"
  vaults = "required"
}
