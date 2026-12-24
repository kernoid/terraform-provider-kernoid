# SPDX-License-Identifier: MIT
data "kernoid_mail_dns" "example" {
  tenant = kernoid_tenant.example.id
  domain = kernoid_domain_verification.example.domain
}

output "mail_records" {
  value = [for record in data.kernoid_mail_dns.example.records : "${record.name} ${record.type} ${record.value}"]
}
