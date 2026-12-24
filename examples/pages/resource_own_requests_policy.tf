# SPDX-License-Identifier: MIT
resource "kernoid_own_requests_policy" "example" {
  tenant  = kernoid_tenant.example.id
  erasure = false
}
