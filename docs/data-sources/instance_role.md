# Data source kernoid_instance_role

A role of the instance, one of kernoid's own too. The login needs `instance.read`.

## Example

```hcl
data "kernoid_instance_role" "example" {
  name = "instance_auditor"
}
```

## Required

- `name` (string) Its name.

## Read-only

- `builtin` (bool) Whether it is one of kernoid's own.
- `permissions` (set of string) What it allows.
- `tenant_permissions` (set of string) What it allows in every tenant.
