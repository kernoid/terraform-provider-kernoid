# SPDX-License-Identifier: MIT
data "kernoid_identity_provider" "example" {
  tenant = data.kernoid_tenant.example.id
  name   = "Log in with the university"
}
