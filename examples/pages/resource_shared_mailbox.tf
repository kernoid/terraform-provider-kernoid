# SPDX-License-Identifier: MIT
resource "kernoid_shared_mailbox" "example" {
  tenant       = kernoid_tenant.example.id
  address      = "info@${kernoid_domain_verification.example.domain}"
  display_name = "Example"
}
