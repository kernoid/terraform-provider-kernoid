# SPDX-License-Identifier: MIT
resource "kernoid_consent_text" "example" {
  tenant = kernoid_tenant.example.id
  name   = "newsletter"
  texts = {
    en = "I would like the newsletter."
    de = "Ich möchte den Newsletter."
  }
}
