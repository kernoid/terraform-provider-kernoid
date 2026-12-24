# SPDX-License-Identifier: MIT
resource "kernoid_sieve_script" "example" {
  tenant  = kernoid_tenant.example.id
  account = kernoid_shared_mailbox.example.id
  name    = "Sorting"
  content = <<-EOT
    require "fileinto";
    if header :contains "subject" "invoice" { fileinto "Archive"; }
  EOT
}
