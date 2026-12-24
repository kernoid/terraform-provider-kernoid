# SPDX-License-Identifier: MIT
# With the DNS record as a resource, `depends_on` has this wait for it.
resource "kernoid_domain_verification" "example" {
  tenant  = kernoid_tenant.example.id
  domain  = kernoid_domain.example.domain
  timeout = 3600
}
