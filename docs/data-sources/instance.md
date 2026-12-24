# Data source kernoid_instance

The instance the provider works on. The login needs `instance.read`.

## Example

```hcl
data "kernoid_instance" "example" {}

output "issuer" {
  value = data.kernoid_instance.example.issuer
}
```

## Read-only

- `domains` (set of string) All hosts it answers to.
- `id` (string) Its id.
- `issuer` (string) Its issuer in OpenID Connect.
- `login_ui_url` (string) The login page of one's own, if there is one.
- `name` (string) What it is called.
- `own_tenant` (string) The id of the tenant the login belongs to.
- `passkey_rp_id` (string) The domain its passkeys belong to.
- `primary_domain` (string) Its main host.
