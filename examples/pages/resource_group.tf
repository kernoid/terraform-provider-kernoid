# SPDX-License-Identifier: MIT
resource "kernoid_group" "example" {
  tenant    = kernoid_tenant.example.id
  name      = "Editors"
  addresses = ["editors@${kernoid_domain_verification.example.domain}"]
}
