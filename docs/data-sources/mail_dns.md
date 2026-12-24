# Data source kernoid_mail_dns

The DNS records that make a verified domain one of mail: MX, SPF, DKIM and DMARC. A provider for the DNS can publish them from here. That kernoid has looked for them already does not matter.

## Example

```hcl
data "kernoid_mail_dns" "example" {
  tenant = kernoid_tenant.example.id
  domain = kernoid_domain_verification.example.domain
}

output "mail_records" {
  value = [for record in data.kernoid_mail_dns.example.records : "${record.name} ${record.type} ${record.value}"]
}
```

## Required

- `domain` (string) The name of the domain.

## Optional

- `tenant` (string) The id of the tenant. Without it: the provider's `tenant`, else the login's.

## Read-only

- `records` (list of objects) The records, one for each.

## Attributes of `records`

### Read-only

- `name` (string) Its name.
- `purpose` (string) What it is for, such as `mx`, `spf`, `dkim` or `dmarc`.
- `type` (string) Its type: `MX` or `TXT`.
- `value` (string) What it has to say.
