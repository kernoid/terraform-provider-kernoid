# SPDX-License-Identifier: MIT
resource "kernoid_credential_purpose" "example" {
  tenant = kernoid_tenant.example.id
  name   = "Log in with your identity card"
  use    = "login"
  trust  = [kernoid_credential_trust.example.id]
  query = jsonencode({
    credentials = [{
      id     = "card"
      format = "dc+sd-jwt"
      meta   = { vct_values = ["urn:example:identity:1"] }
      claims = [{ path = ["personal_number"] }]
    }]
  })
}
