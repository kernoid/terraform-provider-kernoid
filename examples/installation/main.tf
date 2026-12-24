# SPDX-License-Identifier: MIT
# A whole small installation: one organization with its domain, what its people may and get, who they are, a mailbox and
# a drive they share, and an application of its own. What the server itself is – its database, its hosts, its
# certificates – its configuration file says; `kernoid bootstrap` makes the instance and the login of this provider.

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

variable "people" {
  type        = map(object({ name = string, administrator = optional(bool, false) }))
  description = "Who is there: the part of the address before the @, the name, and who runs the organization."
}

variable "password" {
  type        = string
  sensitive   = true
  ephemeral   = true
  description = "Everybody's first password; they choose their own, or log in with a passkey."
}

variable "client_secret" {
  type        = string
  sensitive   = true
  ephemeral   = true
  description = "The secret of the application's server: 32 random characters or more. The server gets the same."
}

variable "webhook_secret" {
  type        = string
  sensitive   = true
  ephemeral   = true
  description = "What the messages to the application are signed with: whsec_ and the Base64 of 32 random bytes."
}

variable "trust_domain" {
  type        = bool
  default     = false
  description = "Take the domain as verified, without the DNS – for a test."
}

variable "application_url" {
  type    = string
  default = "https://wiki.example.org"
}

# Before `tofu destroy`: false. kernoid lets no active tenant be without its administrator.
variable "active" {
  type        = bool
  default     = true
  description = "Whether the organization's people can log in."
}

locals {
  tenant         = kernoid_tenant.this.id
  domain         = kernoid_domain_verification.this.domain
  administrators = { for name, person in var.people : name => person if person.administrator }
}

# --- The organization and its domain

resource "kernoid_tenant" "this" {
  name   = "Example"
  active = var.active
}

resource "kernoid_language" "this" {
  tenant   = local.tenant
  language = "de"
}

resource "kernoid_domain" "this" {
  tenant = local.tenant
  domain = var.domain
}

resource "kernoid_domain_verification" "this" {
  tenant  = local.tenant
  domain  = kernoid_domain.this.domain
  timeout = 3600
  trust   = var.trust_domain
}

# What goes to the DNS: first the record that shows whose the domain is, then those of its mail.
data "kernoid_mail_dns" "this" {
  tenant = local.tenant
  domain = local.domain
}

output "ownership_record" {
  value = "${kernoid_domain.this.record_name}. ${kernoid_domain.this.record_type} \"${kernoid_domain.this.record_value}\""
}

output "mail_records" {
  value = data.kernoid_mail_dns.this.records
}

# --- What its people may, and what they get

resource "kernoid_mfa_policy" "this" {
  tenant         = local.tenant
  mfa_required   = true
  mfa_grace_days = 14
}

# Whoever has an address here has mail, and with it calendars; files too.
resource "kernoid_service_policy" "this" {
  for_each = { mail = "native", calendars = "with_mail", files = "native" }

  tenant  = local.tenant
  service = each.key
  assign  = each.value
}

resource "kernoid_quota" "this" {
  for_each = { mail = 10, files = 50 }

  tenant  = local.tenant
  service = each.key
  bytes   = each.value * 1024 * 1024 * 1024
}

resource "kernoid_limit" "mail" {
  tenant = local.tenant
  meter  = "mail.sent"
  scope  = "accounts"
  most   = 500
}

resource "kernoid_retention_rule" "this" {
  for_each = toset(["mail.trash", "mail.junk", "files.trash"])

  tenant       = local.tenant
  kind         = each.key
  maximum_days = 30
}

resource "kernoid_privacy_periods" "this" {
  tenant          = local.tenant
  export_due_days = 30
  erase_due_days  = 30
}

# --- Who they are

resource "kernoid_account" "people" {
  for_each = var.people

  tenant           = local.tenant
  address          = "${each.key}@${local.domain}"
  display_name     = each.value.name
  password         = var.password
  password_version = 1

  depends_on = [kernoid_service_policy.this]
}

resource "kernoid_role_assignment" "administrators" {
  for_each = local.administrators

  tenant         = local.tenant
  role           = "tenant_admin"
  principal_kind = "account"
  principal      = kernoid_account.people[each.key].id
}

resource "kernoid_group" "office" {
  tenant    = local.tenant
  name      = "Office"
  addresses = ["office@${local.domain}"]
}

resource "kernoid_group_membership" "office" {
  for_each = var.people

  tenant  = local.tenant
  group   = kernoid_group.office.id
  account = kernoid_account.people[each.key].id
}

# --- What they share

resource "kernoid_shared_mailbox" "info" {
  tenant       = local.tenant
  address      = "info@${local.domain}"
  display_name = "Example"
}

resource "kernoid_mail_share" "info" {
  tenant         = local.tenant
  account        = kernoid_shared_mailbox.info.id
  principal_kind = "group"
  principal      = kernoid_group.office.id
  rights         = "lrswite"
  send_as        = true
}

resource "kernoid_drive" "office" {
  tenant = local.tenant
  name   = "Office"
  quota  = 100 * 1024 * 1024 * 1024
}

resource "kernoid_drive_share" "office" {
  tenant         = local.tenant
  drive          = kernoid_drive.office.id
  principal_kind = "group"
  principal      = kernoid_group.office.id
  rights         = "ranw"
}

# --- An application of theirs

resource "kernoid_project" "wiki" {
  tenant         = local.tenant
  name           = "Wiki"
  role_assertion = true
  role_check     = true
}

resource "kernoid_project_role" "wiki" {
  tenant       = local.tenant
  project      = kernoid_project.wiki.id
  key          = "writer"
  display_name = "Writes"
}

resource "kernoid_project_authorization" "wiki" {
  tenant         = local.tenant
  project        = kernoid_project.wiki.id
  role           = kernoid_project_role.wiki.key
  principal_kind = "group"
  principal      = kernoid_group.office.id
}

resource "kernoid_application" "wiki" {
  tenant                    = local.tenant
  project                   = kernoid_project.wiki.id
  name                      = "Wiki"
  kind                      = "confidential"
  redirect_uris             = ["${var.application_url}/callback"]
  post_logout_redirect_uris = ["${var.application_url}/"]
  client_secret             = var.client_secret
  client_secret_version     = 1
}

# It hears at once of who comes and goes.
resource "kernoid_webhook" "wiki" {
  tenant         = local.tenant
  name           = "Wiki"
  url            = "${var.application_url}/kernoid"
  events         = ["account.added", "account.changed", "account.deactivated", "account.removed"]
  secret         = var.webhook_secret
  secret_version = 1
}

data "kernoid_instance" "this" {}

output "issuer" {
  value = data.kernoid_instance.this.issuer
}

output "client_id" {
  value = kernoid_application.wiki.id
}
