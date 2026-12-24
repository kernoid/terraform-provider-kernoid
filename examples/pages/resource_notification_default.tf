# SPDX-License-Identifier: MIT
resource "kernoid_notification_default" "example" {
  tenant    = kernoid_tenant.example.id
  program   = "kernoid"
  kind      = "link.arrivals"
  channels  = ["mail"]
  delivery  = { every = "daily", at = "08:00" }
  time_zone = "Europe/Berlin"
}
