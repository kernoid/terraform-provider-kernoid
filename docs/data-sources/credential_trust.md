# Data source kernoid_credential_trust

Which credentials of others the instance takes, by the id or the name of the configuration: for a `kernoid_credential_purpose` of a tenant whose administrator does not manage the instance.

## Example

```hcl
data "kernoid_credential_trust" "example" {
  name = "Identity cards"
}
```

## Optional

- `id` (string) Its id.
- `name` (string) What it is called.

## Read-only

- `credential_type` (string) Their type.
- `format` (string) The format of the credentials.
