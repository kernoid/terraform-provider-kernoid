# SPDX-License-Identifier: MIT
# Everybody gets files, once an administrator has approved it.
resource "kernoid_service_policy" "example" {
  tenant   = kernoid_tenant.example.id
  service  = "files"
  assign   = "all"
  approval = true
}
