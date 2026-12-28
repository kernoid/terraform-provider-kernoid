<!-- SPDX-License-Identifier: MIT -->
# Changelog

## [0.12.0] – 2026-12-28

Made with kernoid 0.12 and tested with it. The resources are as before: what 0.11 and 0.12 added to kernoid's API – logins
of apps and app passwords – is used rather than set up. The number follows kernoid's from now on.

- On `kernoid-codec`, `kernoid-crypt` and `kernoid-http` 0.12.
- The archives bring the licences of what others made and is in the provider (`licenses.txt`).
- Building the provider takes Rust 1.99.
- The program for macOS names neither the home directory nor the account it was built in, whatever compiler flags a
  library writes into it.

## [0.10.0] – 2026-12-24

The first release. It needs kernoid 0.10 and OpenTofu 1.11.

- The engine, `kernoid-tofu`: OpenTofu's plugin protocol, version 6, in Rust – resources with nested, computed,
  defaulted, sensitive and write-only attributes, data sources, ephemeral resources, import by id and by identity,
  upgrades of old state, `moved` between types, cancellation.
- The engine writes the reference of a schema as Markdown (`Schema::reference`, `Plugin::described`).
- The provider: login as a service account, whose tokens it renews, or with a token (`url`, `client_id`,
  `client_secret`, `token`, `tenant`).
- Resources for everything of kernoid 0.10 that is set up rather than used:
  - the instance: `kernoid_instance` (only imported), `_instance_domain`, `_instance_role`, `_instance_role_assignment`,
    `_instance_webhook`, `_credential_trust`;
  - tenants: `_tenant`, `_domain`, `_domain_verification`, `_tenant_service`, `_tenant_module`, `_language`, `_quota`,
    `_login_policy`, `_mfa_policy`, `_registration_policy`, `_service_policy`, `_encryption_policy`,
    `_notification_default`, `_limit`, `_role`, `_role_assignment`, `_webhook`, `_scim_token`;
  - what is kept of people: `_retention_rule`, `_hold`, `_privacy_periods`, `_own_requests_policy`, `_consent_text`;
  - people: `_account`, `_account_quota`, `_group`, `_group_membership`, `_shared_mailbox`, `_mail_share`,
    `_sieve_script`, `_collection_share`, `_service_account`, `_service_account_secret`;
  - applications and logins: `_project`, `_project_role`, `_project_authorization`, `_project_grant`, `_application`,
    `_identity_provider`, `_credential_purpose`, `_credential_type`, `_credential_issuer`;
  - files: `_drive`, `_drive_folder`, `_drive_share`.
- Data sources: `kernoid_instance`, `_instance_role`, `_credential_trust`, `_tenant`, `_domain`, `_mail_dns`, `_account`,
  `_collection`, `_group`, `_role`, `_project`, `_application`, `_identity_provider`, `_service_account`, `_drive`. An
  ephemeral `kernoid_service_account_secret`.
- Destroying tenants, accounts, service accounts and shared mailboxes deactivates them; `delete_on_destroy` deletes them
  for good, and `delete_content` a tenant that is still used.
- An account's services are `mail`, `calendars` and `files`. Calendars that come with mail are no change.
- Secrets that kernoid makes – of service accounts, for SCIM – are in the state only encrypted to a key of the user's.
- `scripts/acceptance.py`: all of it with the real OpenTofu against a real kernoid.
