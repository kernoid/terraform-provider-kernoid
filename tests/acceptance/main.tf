# SPDX-License-Identifier: MIT
# One of everything, for scripts/acceptance.py. `changed` changes whatever can change in place.

terraform {
  required_providers {
    kernoid = { source = "kernoid/kernoid" }
  }
}

variable "changed" {
  type    = bool
  default = false
}

variable "public_key" {
  type = string
}

variable "password" {
  type      = string
  sensitive = true
  ephemeral = true
}

variable "client_secret" {
  type      = string
  sensitive = true
  ephemeral = true
}

variable "webhook_secret" {
  type      = string
  sensitive = true
  ephemeral = true
}

variable "certificate" {
  type = string
}

provider "kernoid" {}

data "kernoid_instance" "this" {}

resource "kernoid_tenant" "acme" {
  name = var.changed ? "ACME GmbH" : "ACME"
}

locals {
  tenant = kernoid_tenant.acme.id
}

resource "kernoid_domain" "acme" {
  tenant = local.tenant
  domain = "acme.test"
}

resource "kernoid_domain_verification" "acme" {
  tenant = local.tenant
  domain = kernoid_domain.acme.domain
  trust  = true
}

resource "kernoid_login_policy" "acme" {
  tenant         = local.tenant
  usernames      = true
  password_reset = var.changed
}

resource "kernoid_mfa_policy" "acme" {
  tenant         = local.tenant
  mfa_required   = var.changed
  mfa_grace_days = 14
}

resource "kernoid_registration_policy" "acme" {
  tenant  = local.tenant
  allowed = true
  domains = var.changed ? [kernoid_domain_verification.acme.domain] : []
}

resource "kernoid_service_policy" "files" {
  tenant   = local.tenant
  service  = "files"
  assign   = var.changed ? "all" : "native"
  approval = true
}

resource "kernoid_service_policy" "calendars" {
  tenant  = local.tenant
  service = "calendars"
  assign  = var.changed ? "all" : "with_mail"
}

resource "kernoid_tenant_service" "relay" {
  tenant  = local.tenant
  service = "relay"
  enabled = var.changed
}

resource "kernoid_account" "ada" {
  tenant           = local.tenant
  address          = "${var.changed ? "ada.l" : "ada"}@${kernoid_domain_verification.acme.domain}"
  display_name     = var.changed ? "Ada Lovelace" : "Ada"
  aliases          = var.changed ? ["countess@acme.test"] : ["lovelace@acme.test", "a@acme.test"]
  services         = var.changed ? ["mail"] : ["mail", "files"]
  password         = var.password
  password_version = var.changed ? 2 : 1
  # The rule decides whether calendars come with mail.
  depends_on = [kernoid_service_policy.calendars]
}

resource "kernoid_account" "guest" {
  tenant         = local.tenant
  display_name   = "Guest"
  username       = var.changed ? "visitor" : "guest"
  email          = "guest@elsewhere.example"
  email_verified = var.changed
  active         = !var.changed
  services       = var.changed ? ["calendars"] : []
  depends_on     = [kernoid_login_policy.acme, kernoid_service_policy.calendars]
}

# With the rule `with_mail` it has calendars whether they are named or not.
resource "kernoid_account" "both" {
  tenant            = local.tenant
  address           = "both@${kernoid_domain_verification.acme.domain}"
  display_name      = "Both"
  services          = ["mail", "calendars"]
  delete_on_destroy = true
  depends_on        = [kernoid_service_policy.calendars]
}

resource "kernoid_shared_mailbox" "info" {
  tenant            = local.tenant
  address           = "info@${kernoid_domain_verification.acme.domain}"
  display_name      = var.changed ? "Information" : "Info"
  delete_on_destroy = true
}

resource "kernoid_mail_share" "editors" {
  tenant         = local.tenant
  account        = kernoid_shared_mailbox.info.id
  principal_kind = "group"
  principal      = kernoid_group.editors.id
  rights         = var.changed ? "lrs" : "lrswite"
  send_as        = var.changed
}

resource "kernoid_sieve_script" "info" {
  tenant  = local.tenant
  account = kernoid_shared_mailbox.info.id
  name    = "Sorting"
  content = var.changed ? "keep;\n" : "require \"fileinto\";\nfileinto \"Archive\";\n"
}

data "kernoid_collection" "calendar" {
  tenant  = local.tenant
  account = kernoid_account.both.id
  kind    = "calendar"
}

resource "kernoid_collection_share" "editors" {
  tenant         = local.tenant
  account        = kernoid_account.both.id
  collection     = data.kernoid_collection.calendar.id
  principal_kind = "group"
  principal      = kernoid_group.editors.id
  level          = var.changed ? "write" : "read"

  lifecycle {
    ignore_changes = [collection]
  }
}

resource "kernoid_language" "acme" {
  tenant   = local.tenant
  language = var.changed ? "en" : "de"
}

resource "kernoid_quota" "all" {
  for_each = toset(["mail", "files", "relay"])
  tenant   = local.tenant
  service  = each.key
  bytes    = var.changed ? 2000000000 : 1000000000
}

resource "kernoid_account_quota" "info" {
  tenant  = local.tenant
  account = kernoid_shared_mailbox.info.id
  service = "mail"
  bytes   = var.changed ? 3000000000 : 4000000000
}

resource "kernoid_tenant_module" "jitsi" {
  tenant  = local.tenant
  module  = "jitsi"
  enabled = !var.changed
}

resource "kernoid_encryption_policy" "acme" {
  tenant = local.tenant
  mail   = var.changed ? "allowed" : "forbidden"
  vaults = "allowed"
}

resource "kernoid_notification_default" "links" {
  tenant    = local.tenant
  program   = "kernoid"
  kind      = "link.arrivals"
  channels  = ["mail"]
  delivery  = var.changed ? { every = "weekly", day = "monday", at = "08:00" } : { every = "daily", at = "08:00" }
  time_zone = "Europe/Berlin"
}

resource "kernoid_limit" "accounts" {
  tenant = local.tenant
  meter  = "mail.sent"
  scope  = "accounts"
  most   = var.changed ? 400 : 500
}

resource "kernoid_limit" "info" {
  tenant = local.tenant
  meter  = "mail.sent"
  scope  = kernoid_shared_mailbox.info.id
  most   = 100
}

resource "kernoid_retention_rule" "trash" {
  tenant       = local.tenant
  kind         = "mail.trash"
  maximum_days = var.changed ? 60 : 30
}

resource "kernoid_privacy_periods" "acme" {
  tenant          = local.tenant
  export_due_days = 30
  erase_due_days  = var.changed ? null : 30
  grace_days      = var.changed ? 10 : 7
}

resource "kernoid_own_requests_policy" "acme" {
  tenant  = local.tenant
  erasure = var.changed
}

resource "kernoid_hold" "ada" {
  tenant  = local.tenant
  account = kernoid_account.ada.id
  reason  = "A case"
  end     = "2090-12-31T00:00:00Z"
}

resource "kernoid_consent_text" "news" {
  tenant = local.tenant
  name   = "newsletter"
  covers = ["newsletter"]
  texts  = var.changed ? { en = "I want news.", de = "Ich will Neues." } : { en = "I want news." }
}

resource "kernoid_webhook" "staff" {
  tenant         = local.tenant
  name           = var.changed ? "Staff list" : "Staff"
  url            = "https://staff.example/kernoid"
  events         = var.changed ? ["account.added", "account.removed"] : ["account.added"]
  active         = !var.changed
  secret         = var.webhook_secret
  secret_version = var.changed ? 2 : 1
}

resource "kernoid_instance_webhook" "watch" {
  name           = "Watch"
  url            = var.changed ? "https://watch.example/other" : "https://watch.example/kernoid"
  events         = ["tenant.added"]
  active         = false
  secret         = var.webhook_secret
  secret_version = 1
}

resource "kernoid_instance_domain" "other" {
  domain = "login.acme.test"
}

resource "kernoid_instance_role" "observer" {
  name        = "observer"
  permissions = var.changed ? ["instance.read", "tenants.manage"] : ["instance.read"]
}

data "kernoid_account" "administrator" {
  tenant  = data.kernoid_instance.this.own_tenant
  address = "admin@home.test"
}

resource "kernoid_instance_role_assignment" "observer" {
  role           = kernoid_instance_role.observer.name
  principal_kind = "account"
  principal      = data.kernoid_account.administrator.id
}

resource "kernoid_scim_token" "directory" {
  tenant     = local.tenant
  name       = "Directory"
  public_key = var.public_key
}

resource "kernoid_credential_trust" "cards" {
  name            = var.changed ? "Identity cards" : "Cards"
  format          = "dc+sd-jwt"
  credential_type = "urn:example:identity:1"
  anchors         = [var.certificate]
  subject_claims  = [["personal_number"]]
}

resource "kernoid_credential_purpose" "login" {
  tenant = local.tenant
  name   = var.changed ? "Log in with your identity card" : "Log in"
  use    = "login"
  trust  = [kernoid_credential_trust.cards.id]
  query = jsonencode({
    credentials = [{
      id     = "card"
      format = "dc+sd-jwt"
      meta   = { vct_values = ["urn:example:identity:1"] }
      claims = [{ path = ["personal_number"] }]
    }]
  })
}

resource "kernoid_credential_type" "employee" {
  tenant        = local.tenant
  name          = "employee"
  title         = var.changed ? "Employee of ACME" : "Employee"
  claims        = ["tenant", "name"]
  formats       = ["dc+sd-jwt"]
  lifetime_secs = 7776000
}

resource "kernoid_credential_issuer" "acme" {
  tenant             = local.tenant
  wallet_attestation = var.changed ? "off" : "optional"
  attesters          = [var.certificate]
}

resource "kernoid_drive_folder" "accounts" {
  tenant = local.tenant
  drive  = kernoid_drive.shared.id
  name   = "Accounts"
}

resource "kernoid_drive_share" "accounts" {
  tenant         = local.tenant
  drive          = kernoid_drive.shared.id
  node           = kernoid_drive_folder.accounts.id
  principal_kind = "account"
  principal      = kernoid_account.ada.id
  rights         = var.changed ? "ranw" : "r"
}

resource "kernoid_group" "editors" {
  tenant          = local.tenant
  name            = var.changed ? "All editors" : "Editors"
  members_send_as = var.changed
  addresses       = var.changed ? ["news@acme.test"] : ["editors@${kernoid_domain_verification.acme.domain}"]
}

resource "kernoid_group_membership" "ada" {
  tenant  = local.tenant
  group   = kernoid_group.editors.id
  account = kernoid_account.ada.id
}

resource "kernoid_role" "helpdesk" {
  tenant      = local.tenant
  name        = "helpdesk"
  permissions = var.changed ? ["directory.read", "accounts.manage"] : ["directory.read"]
}

resource "kernoid_role_assignment" "helpdesk" {
  tenant         = local.tenant
  role           = kernoid_role.helpdesk.name
  principal_kind = "group"
  principal      = kernoid_group.editors.id
}

resource "kernoid_project" "todo" {
  tenant         = local.tenant
  name           = var.changed ? "ToDo lists" : "ToDo"
  role_assertion = true
  role_check     = var.changed
}

resource "kernoid_project_role" "user" {
  tenant       = local.tenant
  project      = kernoid_project.todo.id
  key          = "user"
  display_name = var.changed ? "People" : "User"
  group        = var.changed ? "ToDo" : null
}

resource "kernoid_project_authorization" "editors" {
  tenant         = local.tenant
  project        = kernoid_project.todo.id
  role           = kernoid_project_role.user.key
  principal_kind = "group"
  principal      = kernoid_group.editors.id
}

resource "kernoid_project_grant" "home" {
  tenant         = local.tenant
  project        = kernoid_project.todo.id
  granted_tenant = data.kernoid_instance.this.own_tenant
  roles          = [kernoid_project_role.user.key]
}

resource "kernoid_application" "server" {
  tenant                    = local.tenant
  project                   = kernoid_project.todo.id
  name                      = var.changed ? "ToDo server" : "ToDo"
  kind                      = "confidential"
  redirect_uris             = var.changed ? ["https://todo.example/callback", "https://todo.example/other"] : ["https://todo.example/callback"]
  post_logout_redirect_uris = ["https://todo.example/"]
  access_token_format       = "jwt"
  offline_access            = var.changed
  mfa_required              = var.changed
  frontchannel_logout_uri   = var.changed ? null : "https://todo.example/logout"
  client_secret             = var.client_secret
  client_secret_version     = var.changed ? 2 : 1
}

resource "kernoid_application" "browser" {
  tenant        = local.tenant
  project       = kernoid_project.todo.id
  name          = "ToDo in the browser"
  kind          = "public"
  redirect_uris = ["https://todo.example/app"]
}

resource "kernoid_identity_provider" "oidc" {
  tenant                = local.tenant
  name                  = var.changed ? "Example" : "Log in with Example"
  issuer                = "https://idp.example.com/"
  client_id             = "kernoid"
  client_secret         = ephemeral.kernoid_service_account_secret.run.client_secret
  client_secret_version = 1
  domains               = var.changed ? [kernoid_domain_verification.acme.domain] : []
  auto_create           = var.changed
}

resource "kernoid_identity_provider" "saml" {
  tenant = local.tenant
  name   = "SAML"
  issuer = "urn:example:idp"
  active = var.changed
  saml = {
    sso_url         = "https://saml.example.com"
    certificates    = [var.certificate]
    email_attribute = "mail"
    sign_requests   = var.changed
  }
}

resource "kernoid_service_account" "deploy" {
  tenant = local.tenant
  name   = var.changed ? "Deployment" : "Deploy"
}

resource "kernoid_service_account_secret" "deploy" {
  tenant          = local.tenant
  service_account = kernoid_service_account.deploy.id
  public_key      = var.public_key
}

ephemeral "kernoid_service_account_secret" "run" {
  tenant          = local.tenant
  service_account = kernoid_service_account.deploy.id
  lifetime        = 600
}

resource "kernoid_drive" "shared" {
  tenant         = local.tenant
  name           = var.changed ? "Everything" : "Shared"
  quota          = var.changed ? null : 1073741824
  delete_content = true
}

resource "kernoid_drive_share" "editors" {
  tenant         = local.tenant
  drive          = kernoid_drive.shared.id
  principal_kind = "group"
  principal      = kernoid_group.editors.id
  rights         = var.changed ? "r" : "ranw"
}

data "kernoid_tenant" "by_name" {
  name       = kernoid_tenant.acme.name
  depends_on = [kernoid_tenant.acme]
}

data "kernoid_domain" "acme" {
  tenant = local.tenant
  domain = kernoid_domain_verification.acme.domain
}

data "kernoid_account" "ada" {
  tenant  = local.tenant
  address = kernoid_account.ada.address
}

data "kernoid_group" "editors" {
  tenant = local.tenant
  id     = kernoid_group_membership.ada.group
}

data "kernoid_role" "admin" {
  tenant = local.tenant
  name   = "tenant_admin"
}

data "kernoid_project" "todo" {
  tenant = local.tenant
  name   = kernoid_project.todo.name
}

data "kernoid_application" "server" {
  tenant = local.tenant
  id     = kernoid_application.server.id
}

data "kernoid_identity_provider" "oidc" {
  tenant = local.tenant
  id     = kernoid_identity_provider.oidc.id
}

data "kernoid_service_account" "deploy" {
  tenant = local.tenant
  id     = kernoid_service_account.deploy.id
}

data "kernoid_drive" "shared" {
  tenant = local.tenant
  id     = kernoid_drive.shared.id
}

data "kernoid_instance_role" "auditor" {
  name = "instance_auditor"
}

data "kernoid_credential_trust" "cards" {
  name = kernoid_credential_trust.cards.name
}

data "kernoid_mail_dns" "acme" {
  tenant = local.tenant
  domain = kernoid_domain_verification.acme.domain
}

output "found" {
  value = {
    tenant     = data.kernoid_tenant.by_name.id == local.tenant
    domain     = data.kernoid_domain.acme.verified
    account    = data.kernoid_account.ada.id == kernoid_account.ada.id
    group      = data.kernoid_group.editors.members == toset([kernoid_account.ada.id])
    role       = data.kernoid_role.admin.builtin
    project    = data.kernoid_project.todo.id == kernoid_project.todo.id
    server     = data.kernoid_application.server.kind == "confidential"
    idp        = data.kernoid_identity_provider.oidc.redirect_uri == kernoid_identity_provider.oidc.redirect_uri
    deploy     = data.kernoid_service_account.deploy.active
    drive      = data.kernoid_drive.shared.name == kernoid_drive.shared.name
    auditor    = data.kernoid_instance_role.auditor.builtin
    trust      = data.kernoid_credential_trust.cards.id == kernoid_credential_trust.cards.id
    mail_dns   = contains(data.kernoid_mail_dns.acme.records[*].type, "MX")
    collection = data.kernoid_collection.calendar.name != ""
    has_issuer = startswith(data.kernoid_instance.this.issuer, "http://")
  }
}

output "secret" {
  value = kernoid_service_account_secret.deploy.encrypted_secret
}

output "service_client_id" {
  value = kernoid_service_account_secret.deploy.client_id
}

output "token" {
  value = kernoid_scim_token.directory.encrypted_token
}

output "scim_endpoint" {
  value = kernoid_scim_token.directory.endpoint
}
