# SPDX-License-Identifier: MIT
resource "kernoid_mfa_policy" "example" {
  tenant         = kernoid_tenant.example.id
  mfa_required   = true
  mfa_grace_days = 14
}
