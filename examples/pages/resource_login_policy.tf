# SPDX-License-Identifier: MIT
resource "kernoid_login_policy" "example" {
  tenant         = kernoid_tenant.example.id
  usernames      = true
  password_reset = true
}
