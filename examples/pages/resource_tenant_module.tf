# SPDX-License-Identifier: MIT
resource "kernoid_tenant_module" "example" {
  tenant = kernoid_tenant.example.id
  module = "jitsi"
}
