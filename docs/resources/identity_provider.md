# Resource kernoid_identity_provider

A provider of others that people of the tenant log in with: OpenID Connect, or SAML 2.0 with `saml`. `redirect_uri` is what to register there. One that accounts are linked with is not removed.

## Example

```hcl
variable "provider_secret" {
  type      = string
  sensitive = true
  ephemeral = true
}

resource "kernoid_identity_provider" "example" {
  tenant                = kernoid_tenant.example.id
  name                  = "Log in with the university"
  issuer                = "https://login.university.example"
  client_id             = "kernoid"
  client_secret         = var.provider_secret
  client_secret_version = 1
  auto_create           = true
}

# To be registered at the provider.
output "redirect_uri" {
  value = kernoid_identity_provider.example.redirect_uri
}
```

## Required

- `issuer` (string) The issuer's address, or with SAML the entity id of the provider.
- `name` (string) What the button of the login page says.

## Optional

- `active` (bool) Whether one can log in with it. Default: `true`.
- `auto_create` (bool) Whether someone unknown gets an account at the first login. Default: `false`.
- `auto_link` (bool) Whether a login belongs to the account with the same verified address. Default: `false`.
- `client_id` (string) The client id the provider gave. Needed unless `saml` is set.
- `client_secret` (string, write-only) The secret that goes with it. Without one kernoid logs in to the provider with PKCE alone.
- `client_secret_version` (number) Any number; `client_secret` is set again when it changes, since nobody can see that otherwise.
- `domains` (set of string) Whoever enters an address on one of these is sent to the provider. They are verified domains. Default: `[]`.
- `instance_wide` (bool) Whether all tenants of the instance use it. The login needs `instance.manage`. Default: `false`. A change replaces the object.
- `register` (bool) Whether people may register with it, if the tenant allows that. Default: `false`.
- `saml` (object) Set for a SAML 2.0 provider.
- `scopes` (set of string) What kernoid asks the provider for. By default `openid`, `email` and `profile`.
- `sync_profile` (bool) Whether the name is taken over at every login. Default: `false`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Read-only

- `id` (string) Its id.
- `redirect_uri` (string) What to register at the provider: the redirect URI, or the ACS URL of SAML.
- `sp_entity_id` (string) With SAML: kernoid's own entity id, which is where its metadata is.

## Attributes of `saml`

### Required

- `certificates` (set of string) The certificates the provider signs with, as PEM or as Base64 of the DER.
- `sso_url` (string) Where people are sent to log in.

### Optional

- `email_attribute` (string) The attribute with the email address.
- `name_attribute` (string) The attribute with the person's name.
- `sign_requests` (bool) Whether kernoid signs its requests. Default: `false`.
- `slo_url` (string) Where logouts are sent.

## Import

The id is `<tenant>/<id>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_identity_provider.example
  id = "…"
}
```
