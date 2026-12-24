# Resource kernoid_webhook

A service that hears of administration events of a tenant. Each message is signed with `secret` (Standard Webhooks). The secret is chosen here, best as an ephemeral value or a variable, so that the service and kernoid get the same; it is not in the state. When it changes, the former one signs beside it for `secret_overlap_hours`.

Whether messages arrive is not configuration: a webhook kernoid has given up on since its service did not answer is no change here. The web app shows it, and switches it on again. The login needs `webhooks.manage`.

## Example

```hcl
variable "webhook_secret" {
  type      = string
  sensitive = true
  ephemeral = true
}

resource "kernoid_webhook" "example" {
  tenant         = kernoid_tenant.example.id
  name           = "Staff list"
  url            = "https://staff.example.org/kernoid"
  events         = ["account.added", "account.removed"]
  secret         = var.webhook_secret
  secret_version = 1
}
```

## Required

- `events` (set of string) The types of events it hears of, such as `account.added`; `GET /v1/webhook-event-types` lists them.
- `name` (string) What it is called.
- `secret` (string, write-only) What the messages are signed with: `whsec_` and the Base64 of 32 to 64 random bytes, such as from `echo "whsec_$(openssl rand -base64 32)"`.
- `url` (string) Where the messages go: an `https` address.

## Optional

- `active` (bool) Whether messages are sent. Default: `true`.
- `secret_overlap_hours` (number) How many hours the former secret goes on signing beside a new one. Default: `24`.
- `secret_version` (number) Any number; `secret` is set again when it changes, since nobody can see that otherwise.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Read-only

- `id` (string) Its id.

## Import

The id is `<tenant>/<id>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_webhook.example
  id = "…"
}
```
