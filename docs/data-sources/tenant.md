# Data source kernoid_tenant

A tenant of the instance, by its id or its name. The login needs `instance.read`.

## Example

```hcl
data "kernoid_tenant" "example" {
  name = "Example"
}
```

## Optional

- `id` (string) Its id.
- `name` (string) What it is called.

## Read-only

- `active` (bool) Whether it can be used.
