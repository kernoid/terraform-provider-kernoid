# SPDX-License-Identifier: MIT
# The group reads, sorts, deletes and answers.
resource "kernoid_mail_share" "example" {
  tenant         = kernoid_tenant.example.id
  account        = kernoid_shared_mailbox.example.id
  principal_kind = "group"
  principal      = kernoid_group.example.id
  rights         = "lrswite"
  send_as        = true
}
