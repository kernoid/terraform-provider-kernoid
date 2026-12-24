# Resource kernoid_mail_share

What an account or a group may do with the mail of an account – most of all of a `kernoid_shared_mailbox` –, or with one of its mailboxes. What the person shares themselves is left alone.

## Example

```hcl
# The group reads, sorts, deletes and answers.
resource "kernoid_mail_share" "example" {
  tenant         = kernoid_tenant.example.id
  account        = kernoid_shared_mailbox.example.id
  principal_kind = "group"
  principal      = kernoid_group.example.id
  rights         = "lrswite"
  send_as        = true
}
```

## Required

- `account` (string) The id of the account whose mail it is. A change replaces the object.
- `principal` (string) The id of the account or the group. A change replaces the object.
- `principal_kind` (string) Who gets it: `account` (a service account too) or `group`. A change replaces the object.
- `rights` (string) Letters of `lrswipkxtea` (RFC 4314), in this order: **l**ook up, **r**ead, keep **s**een, **w**rite flags, **i**nsert, **p**ost, ma**k**e mailboxes, delete them (**x**), delete messages (**t**), **e**xpunge, **a**dminister. `lrswite` reads, sorts and deletes.

## Optional

- `mailbox` (string) The id of one mailbox. Without it all its mail is shared. A change replaces the object.
- `send_as` (bool) Whether they may send mail from the addresses of the account. Default: `false`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is `<tenant>/<account>/<principal_kind>/<principal>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. A share of one mailbox has `#<mailbox>` after it.

```hcl
import {
  to = kernoid_mail_share.example
  id = "…"
}
```
