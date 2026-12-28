# Plan

## Done: the engine

`kernoid-tofu` speaks `tfplugin6.10`, the version of OpenTofu 1.13. Not in it, each because nothing needs it yet:

- nested *blocks* (`rule { … }`) – nested attributes (`rules = [{ … }]`) do the same and are what the protocol
  recommends for version 6;
- functions of a provider, and deferred changes (`deferral_allowed`);
- identities of more than one schema version;
- computed or defaulted attributes within a set, whose elements cannot be told apart.

## Done: the provider

Everything of kernoid's administration API (its KPR 0024) that is set up rather than used: the resources in
`docs/resources/`, compared with the description of the API of kernoid 0.10, operation by
operation, and with what 0.12 changed in it. Not in it, on purpose:

- **What happens:** mail and files themselves, sessions, the audit log, the mail queue and what blocks sending, exports
  and erasures and who consented, offers of credentials and the ones issued, status lists, deliveries and tests of
  webhooks, imports and exports, links to set a password.
- **What people do for themselves:** the paths under `/account`, second factors, public links.
- **What programs declare:** kinds of notices and of data, and the lists of what there is (meters, types of events).
- **Keys kernoid makes and changes itself:** for signing, for SAML, for credentials, for DKIM.
- **What must not be seen:** a tenant's recovery key is made in the browser, so that no server and no state ever has it.
- **What this provider's login depends on:** the instance's main host and the domain of its passkeys.
- **What has no API:** LDAP is a matter of the server's configuration file, as are the limits for all tenants and which
  modules there are.

## Open

- `If-Match`: the provider does not send it. A group's version changes with every member, an account's with every
  address, so parallel resources of one run would refuse each other. If two change the same attribute between a plan and
  its apply, the later one wins.
- Where an error of kernoid names no member it is about, the provider concludes the attribute from the text.
- A data source that depends on a resource with a pending change is read at the apply alone; what needs an id from it is
  planned anew (`kernoid_collection` and `ignore_changes` on its page).
- The wait for a domain has been tried with `trust` and with a record that never comes, not with a real DNS.
- Whether the registry shows the pages of ephemeral resources (`docs/ephemeral-resources/`).
- Whether Terraform's own program works with it. It speaks the same protocol, but nobody has tried; the provider is made
  for OpenTofu.
