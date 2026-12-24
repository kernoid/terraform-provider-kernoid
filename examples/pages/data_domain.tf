# SPDX-License-Identifier: MIT
data "kernoid_domain" "example" {
  tenant = data.kernoid_tenant.example.id
  domain = "example.org"
}
