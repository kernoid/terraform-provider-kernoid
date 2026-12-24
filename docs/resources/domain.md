# Resource kernoid_domain

A domain of a tenant. Addresses can be made on it once it is verified: put the TXT record of `record_name`, `record_type` and `record_value` into its DNS, then `kernoid_domain_verification` waits until kernoid has seen it.

kernoid does not let go of a domain with addresses of accounts: when only deactivated ones are left, destroying the domain leaves it with the tenant and says so. Deleting them for good (`delete_on_destroy`) frees it. While an active account or a group has an address on it, destroying it fails.

## Example

```hcl
resource "kernoid_domain" "example" {
  tenant = kernoid_tenant.example.id
  domain = "example.org"
}

# To be put into the DNS, by hand or with the provider of the DNS.
output "dns_record" {
  value = "${kernoid_domain.example.record_name} ${kernoid_domain.example.record_type} ${kernoid_domain.example.record_value}"
}
```

## Required

- `domain` (string) Its name, such as `example.org`. A change replaces the object.

## Optional

- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Read-only

- `record_name` (string) The name of the DNS record to make.
- `record_type` (string) The type of the record: `TXT`.
- `record_value` (string) What the record says.
- `verified` (bool) Whether it was verified when it was last read; after the first apply that is still `false`. What needs a verified domain refers to `kernoid_domain_verification`.

## Import

The id is `<tenant>/<domain>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_domain.example
  id = "…"
}
```
