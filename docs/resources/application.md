# Resource kernoid_application

An application of a project that people log in to with kernoid (OpenID Connect). Its `id` is the client id.

A confidential application – one with a server of its own – gets its secret from the configuration, best from an ephemeral resource such as `random_password`, which can put the same value where the application reads it. The provider never sees it again, and it is in no plan or state.

## Example

```hcl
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
```

## Required

- `kind` (string) `confidential`: it runs on a server and can keep a secret. `public`: it runs in a browser or on a device, and uses PKCE alone. A change replaces the object.
- `name` (string) What it is called; people see it when they log in.
- `project` (string) The id of the project it belongs to.

## Optional

- `access_token_format` (string) `opaque`: whoever gets an access token asks kernoid about it. `jwt`: they check it themselves (RFC 9068). Default: `"opaque"`.
- `active` (bool) Whether one can log in to it. Default: `true`.
- `backchannel_logout_uri` (string) Gets a logout token when a session ends (Back-Channel Logout 1.0). Public, HTTPS.
- `client_secret` (string, write-only) The secret of a confidential application: 32 to 256 random visible ASCII characters.
- `client_secret_version` (number) Any number; `client_secret` is set again when it changes, since nobody can see that otherwise.
- `consent_required` (bool) Whether people are asked to agree before their first login. Default: `false`.
- `frontchannel_logout_uri` (string) Loaded in a frame when a person logs out (Front-Channel Logout 1.0). HTTPS.
- `mfa_required` (bool) Whether a login to it needs a second factor. Default: `false`.
- `offline_access` (bool) Whether it may ask for refresh tokens that outlive the session. Default: `false`.
- `post_logout_redirect_uris` (set of string) Where they may be sent back to after a logout. Default: `[]`.
- `redirect_uris` (set of string) Where people may be sent back to after the login. A public application needs one. Default: `[]`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Read-only

- `id` (string) Its id.

## Import

The id is `<tenant>/<id>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_application.example
  id = "…"
}
```
