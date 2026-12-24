# Resource kernoid_sieve_script

A Sieve script (RFC 5228) that sorts the mail that comes in for an account, most of all for a shared mailbox. An account has one that is active; activating one here switches off any other. People change theirs themselves, too.

## Example

```hcl
resource "kernoid_sieve_script" "example" {
  tenant  = kernoid_tenant.example.id
  account = kernoid_shared_mailbox.example.id
  name    = "Sorting"
  content = <<-EOT
    require "fileinto";
    if header :contains "subject" "invoice" { fileinto "Archive"; }
  EOT
}
```

## Required

- `account` (string) The id of the account. A change replaces the object.
- `content` (string) The script. kernoid checks it before it takes it.
- `name` (string) What it is called. A change replaces the object.

## Optional

- `active` (bool) Whether it is the one that runs. Default: `true`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<account>/<name>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_sieve_script.example
  id = "…"
}
```
