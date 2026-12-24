# SPDX-License-Identifier: MIT
data "kernoid_instance" "example" {}

output "issuer" {
  value = data.kernoid_instance.example.issuer
}
