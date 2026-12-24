# Resource kernoid_notification_default

How the people of a tenant get a kind of notice unless they choose themselves. What is not set here the kind's own default says, which the program declares. Destroying it lets that hold again. The login needs `tenant.notify.manage`.

## Example

```hcl
resource "kernoid_notification_default" "example" {
  tenant    = kernoid_tenant.example.id
  program   = "kernoid"
  kind      = "link.arrivals"
  channels  = ["mail"]
  delivery  = { every = "daily", at = "08:00" }
  time_zone = "Europe/Berlin"
}
```

## Required

- `kind` (string) The kind of notice. A change replaces the object.
- `program` (string) Who sends it: `kernoid`, or the id of a program's project. A change replaces the object.

## Optional

- `channels` (set of string) Where it goes beside the inbox, which it always goes to: `mail`, `push`.
- `delivery` (object) When mail goes.
- `mail_text` (bool) Whether mail shows the title and the text of the notice.
- `mandatory` (bool) Whether people cannot switch these channels off, if the kind allows that.
- `quiet` (object) Hours in which nothing is pushed or mailed.
- `tenant` (string) The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login. A change replaces the object.
- `time_zone` (string) The time zone of these times, such as `Europe/Berlin`. Else UTC.

## Attributes of `delivery`

### Required

- `every` (string) `now` – at once –, or collected into one mail: `hourly`, `daily`, `weekly`.

### Optional

- `at` (string) At what time, with `daily` and `weekly`.
- `day` (string) On what day, with `weekly`.

## Attributes of `quiet`

### Required

- `end` (string) When they end, on the next day if that is earlier.
- `start` (string) When they begin.

## Import

The id is `<tenant>/<program>/<kind>`. Without the tenant and its slash it is the provider's `tenant`, else the tenant of the login. OpenTofu can also import it by its identity, with the same parts as attributes.

```hcl
import {
  to = kernoid_notification_default.example
  id = "…"
}
```
