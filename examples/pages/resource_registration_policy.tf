# SPDX-License-Identifier: MIT
resource "kernoid_registration_policy" "example" {
  tenant  = kernoid_tenant.example.id
  allowed = true
  domains = [kernoid_domain_verification.example.domain]
}
