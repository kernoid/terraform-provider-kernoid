# SPDX-License-Identifier: MIT
variable "other_tenant" {
  type = string
}

resource "kernoid_project_grant" "example" {
  tenant         = kernoid_tenant.example.id
  project        = kernoid_project.example.id
  granted_tenant = var.other_tenant
  roles          = [kernoid_project_role.example.key]
}
