# SPDX-License-Identifier: MIT
resource "kernoid_domain" "example" {
  tenant = kernoid_tenant.example.id
  domain = "example.org"
}

# To be put into the DNS, by hand or with the provider of the DNS.
output "dns_record" {
  value = "${kernoid_domain.example.record_name} ${kernoid_domain.example.record_type} ${kernoid_domain.example.record_value}"
}
