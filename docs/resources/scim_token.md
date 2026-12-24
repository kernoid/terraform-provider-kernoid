# Resource kernoid_scim_token

A token for a directory that provisions the accounts and groups of a tenant with SCIM 2.0 at `endpoint`. kernoid makes it up; the provider encrypts it to `public_key` and forgets it, so that the state has nothing one could use. Whoever has the private key gets it with

```sh
tofu output -raw token | openssl base64 -d -A | openssl pkeyutl -decrypt -inkey private.pem -pkeyopt rsa_padding_mode:oaep -pkeyopt rsa_oaep_md:sha256 -pkeyopt rsa_mgf1_md:sha256
```

To change one without a gap, use `create_before_destroy` and change `rotation`. It cannot be imported, since nobody knows the token any more. The login needs `provisioning.manage`, `directory.read`, `accounts.manage` and `groups.manage`.

## Example

```hcl
# The key pair of whoever sets up the directory: openssl genrsa -out private.pem 3072
variable "directory_public_key" {
  type = string
}

resource "kernoid_scim_token" "example" {
  tenant     = kernoid_tenant.example.id
  name       = "Directory"
  public_key = var.directory_public_key
}

output "scim_endpoint" {
  value = kernoid_scim_token.example.endpoint
}

output "scim_token" {
  value = kernoid_scim_token.example.encrypted_token
}
```

## Required

- `name` (string) What it is called, such as the name of the directory. A change replaces the object.
- `public_key` (string) An RSA public key of 2048 bits or more, as PEM (`BEGIN PUBLIC KEY`). A change replaces the object.

## Optional

- `rotation` (string) Any text; when it changes there is a new token. A change replaces the object.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Read-only

- `encrypted_token` (string) The token, encrypted with RSA-OAEP (SHA-256) and written as Base64.
- `endpoint` (string) The address to give the directory beside it.
- `id` (string) Its id.
