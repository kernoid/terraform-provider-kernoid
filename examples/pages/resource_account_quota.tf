# SPDX-License-Identifier: MIT
resource "kernoid_account_quota" "example" {
  tenant  = kernoid_tenant.example.id
  account = kernoid_shared_mailbox.example.id
  service = "mail"
  bytes   = 50 * 1024 * 1024 * 1024
}
