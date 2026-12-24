# kernoid provider

Sets up an instance of [kernoid](https://kernoid.dev): tenants, domains, accounts, applications and their rules.

```hcl
terraform {
  required_providers {
    kernoid = {
      source = "kernoid/kernoid"
    }
  }
}

# The login from KERNOID_CLIENT_ID and KERNOID_CLIENT_SECRET.
provider "kernoid" {
  url = "https://id.example.org"
}
```

It needs kernoid 0.10 or later and OpenTofu 1.11 or later.

## The login

The provider logs in as a service account with a role of the instance or of a tenant. A new installation has one at
once:

```sh
kernoid bootstrap --host id.example.org --domain example.org --administrator admin@example.org \
  --service-account tofu --output bootstrap.txt
```

The file has the account's client id and its secret, for `KERNOID_CLIENT_ID` and `KERNOID_CLIENT_SECRET`. The secret of an
account with a role of the instance lasts a year at most. kernoid does not let a service account give rights it does not
have itself, nor make secrets for itself.

With a role of one tenant only, the provider works in that tenant, and nothing has to name it. With a role of the
instance, resources of other tenants say `tenant = …`, or the provider's configuration does for all.

## Secrets

What goes in – passwords, client secrets – is write-only: it is in no plan and no state. OpenTofu cannot see that it has
changed, so each has a number beside it (`password_version`), which changes with it. What comes out is encrypted
(`kernoid_service_account_secret`) or for one run only (the ephemeral resource of the same name).

## What stays

Destroying a tenant, an account, a service account or a shared mailbox deactivates it, and a warning says so: its
content stays, and so does its address; to have it back, import it. A domain with addresses of such accounts stays too.
To destroy a tenant with its administrator, first apply `active = false` for the tenant.

With `delete_on_destroy = true` it is deleted for good, with everything it kept. Nobody can undo that. It counts once it
has been applied – not if it is only written into the configuration before a `tofu destroy` –, and holds for a
replacement as well. A tenant that still has active accounts, drives or projects needs `delete_content = true` beside
it. What is held (`kernoid_hold`) kernoid does not delete, and says so.

Texts of consent stay in any case.

## What others change

Every plan reads what is there. What was changed elsewhere is changed back, what was removed is made anew. kernoid does
not tell whether a password or a secret was changed, so the provider does not see it. If two change the same object at
the same moment, the later one wins.

Some things are everybody's own, and no change here: what people share themselves, what a folder is called once it is
made, that a webhook was given up on. As long as the calendars of a tenant go with mail (`kernoid_service_policy`), an
account with `mail` has them, whether its `services` name them or not.

## What is not here

What happens rather than what is set up: mail and files, sessions, the audit log, requests for what is kept of a person,
the deliveries of webhooks, the credentials that were issued. What people do for themselves – their second factors,
their own shares. Keys kernoid makes and changes itself. The recovery key of a tenant, which a browser makes, so that the
server never sees it. And what the server's own configuration file says: its database and hosts, the directory over
LDAP, the modules there are, its limits for all.

The main host of the instance and the domain of its passkeys are not here either, since the login of this provider
depends on them: `kernoid instance` changes them on the server.

## If something fails on the way

An answer that is lost does not make a second object: the provider repeats requests with the same idempotency key. When
an object was made but not finished, OpenTofu marks it as tainted and would replace it; for tenants and accounts, which
stay, `tofu untaint` and another apply is better.

## Configuration

- `client_id` (string) The client id of the service account to log in with. Else from `KERNOID_CLIENT_ID`.
- `client_secret` (string, sensitive) Its secret. Better from `KERNOID_CLIENT_SECRET`, a variable or an ephemeral resource than written here.
- `tenant` (string) The tenant of everything that names none itself. Else from `KERNOID_TENANT`, else the tenant of the login.
- `token` (string, sensitive) Instead of a service account: a token of the administration API that something else has got. It is not renewed, and lasts a quarter of an hour. Else from `KERNOID_TOKEN`.
- `url` (string) The address of the instance, such as `https://example.org`. Else from `KERNOID_URL`.
