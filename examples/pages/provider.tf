# SPDX-License-Identifier: MIT
terraform {
  required_providers {
    kernoid = {
      source = "kernoid/kernoid"
    }
  }
}

# The login from KERNOID_CLIENT_ID and KERNOID_CLIENT_SECRET.
provider "kernoid" {
  url = "https://id.example.org"
}
