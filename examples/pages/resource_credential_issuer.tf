# SPDX-License-Identifier: MIT
# The certificate of the authority of the wallets, as PEM.
variable "wallet_authority" {
  type = string
}

resource "kernoid_credential_issuer" "example" {
  tenant             = kernoid_tenant.example.id
  wallet_attestation = "required"
  attesters          = [var.wallet_authority]
}
