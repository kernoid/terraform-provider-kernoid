# SPDX-License-Identifier: MIT
resource "kernoid_instance_role" "example" {
  name        = "observer"
  permissions = ["instance.read"]
}
