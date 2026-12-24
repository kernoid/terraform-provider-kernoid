# Resource kernoid_service_account_secret

A secret a service account logs in with. kernoid makes it up; the provider encrypts it to `public_key` and forgets it, so that the state has nothing one could log in with. Whoever has the private key gets it with

```sh
tofu output -raw secret | openssl base64 -d -A | openssl pkeyutl -decrypt -inkey private.pem -pkeyopt rsa_padding_mode:oaep -pkeyopt rsa_oaep_md:sha256 -pkeyopt rsa_mgf1_md:sha256
```

An account has at most five. To change one without a gap, use `create_before_destroy` and change `rotation`. It cannot be imported, since nobody knows the secret any more.

## Example

```hcl
# The key pair of whoever uses the secret: openssl genrsa -out private.pem 3072
variable "public_key" {
  type = string
}

resource "kernoid_service_account_secret" "example" {
  tenant          = kernoid_tenant.example.id
  service_account = kernoid_service_account.example.id
  public_key      = var.public_key
  rotation        = "2027-01"

  lifecycle {
    create_before_destroy = true
  }
}

output "encrypted_secret" {
  value = kernoid_service_account_secret.example.encrypted_secret
}
```

## Required

- `public_key` (string) An RSA public key of 2048 bits or more, as PEM (`BEGIN PUBLIC KEY`). A change replaces the object.
- `service_account` (string) The id of the service account. A change replaces the object.

## Optional

- `expires_at` (string) When it stops to log in, such as `2027-01-31T00:00:00Z`. Needed, and at most 366 days away, for an account with a role of the instance. An expired secret is planned anew. A change replaces the object.
- `rotation` (string) Any text; when it changes there is a new secret. A change replaces the object.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.

## Read-only

- `client_id` (string) The client id to log in with.
- `encrypted_secret` (string) The secret, encrypted with RSA-OAEP (SHA-256) and written as Base64.
- `id` (string) Its id.
