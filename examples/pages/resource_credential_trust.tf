# SPDX-License-Identifier: MIT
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
