# Resource kernoid_credential_trust

Which digital credentials of others the instance takes from wallets: of what type, and from issuers under which authorities. A `kernoid_credential_purpose` says what they are asked for. One that purposes take is not removed. The login needs `instance.manage`.

## Example

```hcl
# Who somebody is, from a wallet. The certificate of the authority, as PEM.
variable "authority" {
  type = string
}

resource "kernoid_credential_trust" "example" {
  name            = "Identity cards"
  format          = "dc+sd-jwt"
  credential_type = "urn:example:identity:1"
  anchors         = [var.authority]
  subject_claims  = [["personal_number"]]
}
```

## Required

- `credential_type` (string) Their type: the `vct` of an SD-JWT VC, or the document type of an mdoc.
- `format` (string) The format of the credentials: `dc+sd-jwt` or `mso_mdoc`.
- `name` (string) What it is called.

## Optional

- `anchors` (list of string) The certificates of the authorities whose issuers count, each as PEM. Default: `[]`.
- `subject_claims` (list of list of string) The claims that together say who somebody is, each as its path; an account is linked by them. Needed to log in with these credentials. Default: `[]`.
- `trusted_list` (object) A signed list of authorities kernoid reads again and again, beside or instead of `anchors`.

## Read-only

- `id` (string) Its id.

## Attributes of `trusted_list`

### Required

- `signers` (list of string) The certificates it may be signed with, each as PEM.
- `url` (string) Its address, with `https`.

### Optional

- `list_of_lists` (bool) Whether it is a list of further lists. Default: `false`.
- `service_types` (list of string) The types of services that count. Without any: all. Default: `[]`.
- `territories` (list of string) Of a list of lists: the territories whose lists are read. Without any: all. Default: `[]`.

## Import

The id is the object's alone: `<id>`. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_credential_trust.example
  id = "…"
}
```
