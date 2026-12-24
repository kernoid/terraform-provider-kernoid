# SPDX-License-Identifier: MIT
resource "kernoid_credential_type" "example" {
  tenant        = kernoid_tenant.example.id
  name          = "employee"
  title         = "Employee of Example"
  claims        = ["tenant", "name"]
  formats       = ["dc+sd-jwt"]
  lifetime_secs = 90 * 24 * 3600
}
