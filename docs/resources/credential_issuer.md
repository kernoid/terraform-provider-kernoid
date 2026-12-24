# Resource kernoid_credential_issuer

Which wallets a tenant issues digital credentials to. There is one for a tenant; destroying it takes every wallet, kernoid's default.

## Example

```hcl
# The certificate of the authority of the wallets, as PEM.
variable "wallet_authority" {
  type = string
}

resource "kernoid_credential_issuer" "example" {
  tenant             = kernoid_tenant.example.id
  wallet_attestation = "required"
  attesters          = [var.wallet_authority]
}
```

## Required

- `wallet_attestation` (string) Whether a wallet has to show an attestation of its provider: `off`, `optional`, `required`.

## Optional

- `attesters` (list of string) The certification authorities of the wallet providers whose attestations count, each as PEM. Default: `[]`.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Import

The id is the tenant's: `<tenant>`. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_credential_issuer.example
  id = "…"
}
```
