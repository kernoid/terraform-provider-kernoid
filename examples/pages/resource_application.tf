# SPDX-License-Identifier: MIT
variable "client_secret" {
  type      = string
  sensitive = true
  ephemeral = true
}

resource "kernoid_application" "example" {
  tenant                    = kernoid_tenant.example.id
  project                   = kernoid_project.example.id
  name                      = "ToDo"
  kind                      = "confidential"
  redirect_uris             = ["https://todo.example.org/callback"]
  post_logout_redirect_uris = ["https://todo.example.org/"]
  client_secret             = var.client_secret
  client_secret_version     = 1
}
