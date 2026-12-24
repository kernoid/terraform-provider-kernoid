# SPDX-License-Identifier: MIT
data "kernoid_role" "example" {
  tenant = data.kernoid_tenant.example.id
  name   = "tenant_admin"
}
