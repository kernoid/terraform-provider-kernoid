# Resource kernoid_consent_text

A text the people of a tenant consent to. A version never changes: another text or another list of what it covers is published as the next version, and people are asked again.

kernoid removes no text, since it shows what somebody agreed to. Destroying one only forgets it here. The login needs `privacy.manage`.

## Example

```hcl
resource "kernoid_consent_text" "example" {
  tenant = kernoid_tenant.example.id
  name   = "newsletter"
  texts = {
    en = "I would like the newsletter."
    de = "Ich möchte den Newsletter."
  }
}
```

## Required

- `name` (string) Its name for programs, such as `newsletter`. A change replaces the object.
- `texts` (map of string) The text in each language: `{ en = "…", de = "…" }`.

## Optional

- `covers` (set of string) The kinds of data and the purposes it covers. Default: `[]`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Read-only

- `version` (number) The version that is the newest.

## Import

The id is `<tenant>/<name>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_consent_text.example
  id = "…"
}
```
