# SPDX-License-Identifier: MIT
# Each account may write to 500 recipients a day, the one of the newsletter to any number.
resource "kernoid_limit" "example" {
  tenant = kernoid_tenant.example.id
  meter  = "mail.sent"
  scope  = "accounts"
  most   = 500
}

resource "kernoid_limit" "newsletter" {
  tenant = kernoid_tenant.example.id
  meter  = "mail.sent"
  scope  = kernoid_shared_mailbox.example.id
}
