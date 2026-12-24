# SPDX-License-Identifier: MIT
# An organization with a ToDo application: its domain, an administrator, the people who may use the application, and
# what the application needs to log them in.

terraform {
  required_version = ">= 1.11"
  required_providers {
    kernoid = {
      source = "kernoid/kernoid"
    }
  }
}

# Where and as whom: KERNOID_URL, KERNOID_CLIENT_ID and KERNOID_CLIENT_SECRET in the environment.
provider "kernoid" {}

variable "domain" {
  type        = string
  description = "The organization's domain."
}

variable "administrator" {
  type        = string
  description = "The first administrator's address, on the domain."
}

variable "password" {
  type        = string
  sensitive   = true
  ephemeral   = true
  description = "The administrator's first password."
}

variable "client_secret" {
  type        = string
  sensitive   = true
  ephemeral   = true
  description = "The secret of the application's server: 32 random characters or more. The server gets the same."
}

variable "trust_domain" {
  type        = bool
  default     = false
  description = "Take the domain as verified, without the DNS – for a test."
}

variable "application_url" {
  type    = string
  default = "https://todo.example.org"
}

# Before `tofu destroy`: false. kernoid lets no active tenant be without its administrator.
variable "active" {
  type        = bool
  default     = true
  description = "Whether the organization's people can log in."
}

resource "kernoid_tenant" "this" {
  name   = "Example"
  active = var.active
}

# The domain. Its TXT record goes to the DNS – here it is printed; with the provider of the DNS it can be a resource.
resource "kernoid_domain" "this" {
  tenant = kernoid_tenant.this.id
  domain = var.domain
}

output "dns_record" {
  value = "${kernoid_domain.this.record_name}. ${kernoid_domain.this.record_type} \"${kernoid_domain.this.record_value}\""
}

resource "kernoid_domain_verification" "this" {
  tenant  = kernoid_tenant.this.id
  domain  = kernoid_domain.this.domain
  timeout = 3600
  trust   = var.trust_domain
}

resource "kernoid_mfa_policy" "this" {
  tenant         = kernoid_tenant.this.id
  mfa_required   = true
  mfa_grace_days = 14
}

# Whoever runs the organization.
resource "kernoid_account" "administrator" {
  tenant           = kernoid_tenant.this.id
  address          = var.administrator
  display_name     = "Administrator"
  password         = var.password
  password_version = 1

  depends_on = [kernoid_domain_verification.this]
}

resource "kernoid_role_assignment" "administrator" {
  tenant         = kernoid_tenant.this.id
  role           = "tenant_admin"
  principal_kind = "account"
  principal      = kernoid_account.administrator.id
}

# The application: only who has one of its roles can log in, and its tokens say which.
resource "kernoid_project" "todo" {
  tenant         = kernoid_tenant.this.id
  name           = "ToDo"
  role_assertion = true
  role_check     = true
}

resource "kernoid_project_role" "todo" {
  for_each = { user = "Has lists", manager = "Sees all lists" }

  tenant       = kernoid_tenant.this.id
  project      = kernoid_project.todo.id
  key          = each.key
  display_name = each.value
}

resource "kernoid_application" "todo" {
  tenant                    = kernoid_tenant.this.id
  project                   = kernoid_project.todo.id
  name                      = "ToDo"
  kind                      = "confidential"
  redirect_uris             = ["${var.application_url}/callback"]
  post_logout_redirect_uris = ["${var.application_url}/"]
  client_secret             = var.client_secret
  client_secret_version     = 1
}

# Everybody in the group has the application.
resource "kernoid_group" "todo" {
  tenant = kernoid_tenant.this.id
  name   = "ToDo"
}

resource "kernoid_group_membership" "administrator" {
  tenant  = kernoid_tenant.this.id
  group   = kernoid_group.todo.id
  account = kernoid_account.administrator.id
}

resource "kernoid_project_authorization" "todo" {
  tenant         = kernoid_tenant.this.id
  project        = kernoid_project.todo.id
  role           = kernoid_project_role.todo["user"].key
  principal_kind = "group"
  principal      = kernoid_group.todo.id
}

# What the application's server is configured with, beside the secret.
data "kernoid_instance" "this" {}

output "issuer" {
  value = data.kernoid_instance.this.issuer
}

output "client_id" {
  value = kernoid_application.todo.id
}
