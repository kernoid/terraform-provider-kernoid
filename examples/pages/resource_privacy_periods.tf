# SPDX-License-Identifier: MIT
resource "kernoid_privacy_periods" "example" {
  tenant          = kernoid_tenant.example.id
  export_due_days = 30
  erase_due_days  = 30
  grace_days      = 7
}
