# Resource kernoid_domain_verification

Has kernoid verify a domain and waits until it has: the DNS record of `kernoid_domain` may take a while to be seen. Accounts and groups with addresses on the domain refer to its `domain`, so that they are made after it.

Destroying it does nothing – a domain stays verified until it is removed.

## Example

```hcl
# With the DNS record as a resource, `depends_on` has this wait for it.
resource "kernoid_domain_verification" "example" {
  tenant  = kernoid_tenant.example.id
  domain  = kernoid_domain.example.domain
  timeout = 3600
}
```

## Required

- `domain` (string) Its name, such as `example.org`. A change replaces the object.

## Optional

- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.
- `timeout` (number) How many seconds to wait for the DNS record. Default: `600`.
- `trust` (bool) Takes the domain as verified without asking the DNS – for names that are not public. The login needs `instance.manage`. Default: `false`.

## Import

The id is `<tenant>/<domain>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_domain_verification.example
  id = "…"
}
```
