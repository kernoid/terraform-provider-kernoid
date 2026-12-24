# SPDX-License-Identifier: MIT
resource "kernoid_language" "example" {
  tenant   = kernoid_tenant.example.id
  language = "de"
}
