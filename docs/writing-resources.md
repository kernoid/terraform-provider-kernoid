# Writing a resource

A resource is a type that implements `Resource` of `kernoid-tofu`: a schema, and what creates, reads, updates and
deletes one object. The engine does the rest – it makes the plan from the schema, checks values, fills in defaults,
keeps secrets out of the state.

```rust
use kernoid_tofu::{Attribute, Change, Context, Import, Object, Resource, Result, Schema, State};

pub struct Group;

impl Resource for Group {
    type Client = Api; // what Provider::configure made

    fn schema(&self) -> Schema {
        Schema::new("A group of accounts.")
            .attribute(Attribute::string("name").required().describe("Its name."))
            .attribute(Attribute::string("tenant").default("main").replaces().describe("Where it belongs."))
            .attribute(Attribute::string("secret").write_only().sensitive().describe("Set when it is created."))
            .attribute(Attribute::string("id").computed().keeps().describe("Its id."))
    }

    async fn create(&self, cx: &Context<Api>, change: Change) -> Result<State> {
        let secret: Option<String> = change.config.get("secret")?; // write-only: in the configuration alone
        let id = cx.client()?.add(&change.planned.get::<String>("name")?, secret.as_deref()).await?;
        let mut state = change.into_state();
        state.attributes.set("id", id); // everything that was unknown gets its value
        Ok(state)
    }

    async fn read(&self, cx: &Context<Api>, mut state: State) -> Result<Option<State>> {
        let Some(name) = cx.client()?.find(&state.attributes.get::<String>("id")?).await? else { return Ok(None) };
        state.attributes.set("name", name);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Api>, change: Change) -> Result<State> {
        cx.client()?.rename(&change.planned.get::<String>("id")?, &change.planned.get::<String>("name")?).await?;
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Api>, state: State) -> Result<()> {
        cx.client()?.remove(&state.attributes.get::<String>("id")?).await
    }

    async fn import(&self, _cx: &Context<Api>, of: Import) -> Result<State> {
        let Import::Id(id) = of else { unreachable!("it has no identity") };
        Ok(Object::new().with("id", id).into()) // `read` follows
    }
}

// Stands in for a client of the server.
pub struct Api;
impl Api {
    async fn add(&self, _name: &str, _secret: Option<&str>) -> Result<String> { Ok("1".into()) }
    async fn find(&self, _id: &str) -> Result<Option<String>> { Ok(None) }
    async fn rename(&self, _id: &str, _name: &str) -> Result<()> { Ok(()) }
    async fn remove(&self, _id: &str) -> Result<()> { Ok(()) }
}
```

It is added with `Plugin::new(provider).resource("kernoid_group", Group)`. `DataSource` (one `read`) and `Ephemeral`
(`open`, `renew`, `close`) are written the same way; `example/` has one of each.

## Attributes

| | |
|---|---|
| `.required()` | The configuration sets it. Without this it may. |
| `.computed()` | The provider sets it. `.optional_computed()`: it does where the configuration does not. |
| `.keeps()` | Computed once. Without it, every change of the resource shows the attribute as known after the apply. |
| `.default(value)` | The value where the configuration has none. |
| `.replaces()` | A change deletes the object and creates another. |
| `.sensitive()` | Hidden on the screen, yet in the state. |
| `.write_only()` | Never in plan or state. Add an attribute `<name>_version`: only its change can say that there is a new value. |
| `.check(…)`, `.one_of(…)` | A rule for the value. |
| `Attribute::nested(name, nesting, attributes)` | An object, or a list, a set or a map of objects. |

## Values

`object.get::<T>("name")` reads an attribute as `String`, `bool`, an integer, `Number`, `Vec`, `BTreeMap`, `Object`, or
an `Option` of these. While validating and planning a value may be **unknown**; `Option` calls that `None`, `Maybe`
tells null from unknown.

A result must keep what the plan promised: a known value stays as it was planned, even if the server writes it
differently (another case, another order). Where the server decides, the attribute is computed.

## Failures

- `Err(Error::new(summary, detail))`, or a `Diagnostic` `.at(Path::attribute("name"))`, which shows the line. Neither may
  hold a secret.
- If the object was created and something after that failed: `.with_state(state)`, or nobody knows of the object.
- `read` answers `None` if the object is gone; `delete` succeeds then.
- `cx.warn(…)` warns. `cx.cancel` says that the person pressed Ctrl-C.
- `cx.client()?` fails while the provider's own configuration is not known yet. A `plan` that can do without it still
  lets new objects be planned.

## Later versions

Raise `Schema::version` when stored states do not fit any more, and convert them in `upgrade` – new and removed
attributes alone need neither. `take_over` accepts a state from another type for `moved` blocks. `identity` names the
attributes that tell one object from all others, for `import` blocks with an `identity`.
