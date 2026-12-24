// SPDX-License-Identifier: MIT
//! The example provider under the real OpenTofu. `TOFU` names the program, else it is the one in PATH; without one the
//! tests pass over everything – unless `TOFU` is set, as in CI.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::OnceLock,
    time::{Duration, Instant},
};

use serde_json::{Value as Json, json};

const PROVIDER: &str = env!("CARGO_BIN_EXE_terraform-provider-example");
const ADDRESS: &str = "registry.opentofu.org/kernoid/example";

fn tofu() -> Option<&'static str> {
    static TOFU: OnceLock<Option<String>> = OnceLock::new();
    TOFU.get_or_init(|| {
        let set = std::env::var("TOFU").ok();
        let program = set.clone().unwrap_or_else(|| "tofu".into());
        let works = Command::new(&program).arg("version").output().is_ok_and(|output| output.status.success());
        assert!(works || set.is_none(), "TOFU does not run");
        if !works {
            eprintln!("no tofu: not tested");
        }
        works.then_some(program)
    })
    .as_deref()
}

/// A path as a string of the configuration has it; Windows takes these slashes too.
fn text(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

/// A directory with a configuration, a state and notes.
struct Run {
    dir: PathBuf,
    env: BTreeMap<String, String>,
}

struct Output {
    ok: bool,
    text: String,
}

impl Output {
    #[track_caller]
    fn ok(self) -> String {
        assert!(self.ok, "{}", self.text);
        self.text
    }

    #[track_caller]
    fn fails(self, with: &str) -> String {
        assert!(!self.ok, "{}", self.text);
        // OpenTofu breaks lines where it likes.
        let flat = self.text.replace(['│', '╷', '╵'], "").split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(flat.contains(with), "{}", self.text);
        flat
    }
}

impl Run {
    fn new(name: &str) -> Option<Self> {
        tofu()?;
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("notes")).unwrap();
        let bin = text(Path::new(PROVIDER).parent().unwrap());
        let config =
            format!("provider_installation {{\n  dev_overrides {{ \"{ADDRESS}\" = \"{bin}\" }}\n  direct {{}}\n}}\n");
        fs::write(dir.join("tofurc"), config).unwrap();
        let env = BTreeMap::from([
            ("TF_CLI_CONFIG_FILE".into(), dir.join("tofurc").display().to_string()),
            ("TF_IN_AUTOMATION".into(), "1".into()),
            ("CHECKPOINT_DISABLE".into(), "1".into()),
        ]);
        Some(Self { dir, env })
    }

    fn config(&self, resources: &str) -> &Self {
        let head = "terraform {\n  required_providers {\n    example = { source = \"kernoid/example\" }\n  }\n}\n\
                    provider \"example\" {\n  directory = \"${path.module}/notes\"\n}\n";
        fs::write(self.dir.join("main.tf"), format!("{head}{resources}")).unwrap();
        self
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(tofu().unwrap());
        command.current_dir(&self.dir).args(arguments).env_remove("TF_LOG").envs(&self.env);
        command
    }

    fn tofu(&self, arguments: &[&str]) -> Output {
        let output = self.command(arguments).output().unwrap();
        let text = [output.stdout, output.stderr].map(|bytes| String::from_utf8(bytes).unwrap()).concat();
        Output { ok: output.status.success(), text }
    }

    fn apply(&self) -> Output {
        self.tofu(&["apply", "-auto-approve", "-no-color", "-input=false"])
    }

    fn plan(&self) -> Output {
        self.tofu(&["plan", "-no-color", "-input=false"])
    }

    #[track_caller]
    fn nothing_to_do(&self) {
        let text = self.plan().ok();
        assert!(text.contains("No changes."), "{text}");
    }

    fn state(&self) -> Json {
        serde_json::from_slice(&fs::read(self.dir.join("terraform.tfstate")).unwrap()).unwrap()
    }

    /// The attributes of a resource in the state.
    fn attributes(&self, address: &str) -> Json {
        let (ty, name) = address.split_once('.').unwrap();
        let state = self.state();
        let mut resources = state["resources"].as_array().unwrap().iter();
        let resource = resources.find(|r| r["mode"] == "managed" && r["type"] == ty && r["name"] == name);
        resource.unwrap()["instances"][0]["attributes"].clone()
    }

    fn note(&self, name: &str) -> Json {
        serde_json::from_slice(&fs::read(self.dir.join(format!("notes/{name}.json"))).unwrap()).unwrap()
    }

    fn log(&self) -> String {
        fs::read_to_string(self.dir.join("notes/log")).unwrap_or_default()
    }

    /// Whether any file tofu wrote has `text` in it.
    fn wrote(&self, text: &str) -> bool {
        fs::read_dir(&self.dir).unwrap().flatten().any(|entry| {
            let name = entry.file_name().into_string().unwrap();
            name != "main.tf"
                && entry.path().is_file()
                && fs::read(entry.path()).unwrap().windows(text.len()).any(|part| part == text.as_bytes())
        })
    }
}

#[test]
fn from_the_first_plan_to_destroy() {
    let Some(mut run) = Run::new("life") else { return };
    let tmp = run.dir.join("tmp");
    fs::create_dir(&tmp).unwrap();
    run.env.insert("TMPDIR".into(), tmp.display().to_string());
    let config = |text: &str, name: &str| {
        run.config(&format!(
            r#"
            resource "example_note" "a" {{
              name   = "{name}"
              text   = "{text}"
              labels = {{ b = "2", a = "ü" }}
              tags   = ["y", "x", "y"]
              extra  = {{ list = [1, "two", null], big = 123456789012345678901234567890 }}
              weight = 0.1
              links  = [{{ url = "https://a" }}, {{ url = "https://b", title = "B" }}]
            }}
            data "example_note" "a" {{ name = example_note.a.name }}
            output "text" {{ value = "${{data.example_note.a.text}} ${{example_note.a.id}}" }}
            "#
        ));
    };
    config("one", "a");
    run.tofu(&["validate", "-no-color"]).ok();
    let plan = run.plan().ok();
    assert!(plan.contains("1 to add") && plan.contains("(known after apply)"), "{plan}");
    assert!(plan.contains("\"note:a\"") && plan.contains("\"plain\""), "{plan}");

    assert!(run.apply().ok().contains("1 added"));
    let state = run.attributes("example_note.a");
    assert_eq!(state["revision"], 1);
    assert_eq!(state["format"], "plain");
    assert_eq!(state["tags"], json!(["x", "y"]));
    assert_eq!(state["links"][1], json!({ "url": "https://b", "title": "B", "number": 2 }));
    assert!(fs::read_to_string(run.dir.join("terraform.tfstate")).unwrap().contains("123456789012345678901234567890"));
    assert_eq!(run.tofu(&["output", "-raw", "text"]).ok(), "one note:a");
    run.nothing_to_do();

    // A change in place: the id stays, the revision is known only after.
    config("two", "a");
    let plan = run.plan().ok();
    assert!(plan.contains("0 to add, 1 to change, 0 to destroy"), "{plan}");
    let changes: Vec<_> = plan.lines().filter(|line| line.trim_start().starts_with("~ ")).collect();
    assert!(changes.iter().any(|line| line.contains("revision")), "{plan}");
    assert!(!changes.iter().any(|line| line.contains(" id ") || line.contains("number")), "{plan}");
    run.apply().ok();
    assert_eq!(run.attributes("example_note.a")["revision"], 2);
    run.nothing_to_do();

    // A change of the name replaces it.
    config("two", "b");
    let plan = run.plan().ok();
    assert!(plan.contains("forces replacement") && plan.contains("1 to add, 0 to change, 1 to destroy"), "{plan}");
    run.apply().ok();
    assert!(run.dir.join("notes/b.json").exists() && !run.dir.join("notes/a.json").exists());
    assert_eq!(run.attributes("example_note.a")["revision"], 1);

    // Changed behind its back: put right again. Gone behind its back: made anew.
    fs::write(run.dir.join("notes/b.json"), r#"{"text":"other","format":"markdown","revision":7}"#).unwrap();
    assert!(run.plan().ok().contains("1 to change"));
    run.apply().ok();
    assert_eq!(run.note("b")["text"], "two");
    run.nothing_to_do();
    fs::remove_file(run.dir.join("notes/b.json")).unwrap();
    assert!(run.plan().ok().contains("1 to add"));
    run.apply().ok();

    assert!(run.tofu(&["destroy", "-auto-approve", "-no-color"]).ok().contains("1 destroyed"));
    assert!(!run.dir.join("notes/b.json").exists());
    assert_eq!(run.state()["resources"], json!([]));
    // No socket is left behind.
    assert_eq!(fs::read_dir(tmp).unwrap().count(), 0);
}

#[test]
fn importing() {
    let Some(run) = Run::new("import") else { return };
    fs::write(run.dir.join("notes/a.json"), r#"{"text":"one","format":"plain","revision":3}"#).unwrap();
    let note =
        |name: &str| format!("resource \"example_note\" \"{name}\" {{\n  name = \"{name}\"\n  text = \"one\"\n}}\n");
    run.config(&note("a"));
    run.tofu(&["import", "-no-color", "example_note.a", "a"]).ok();
    assert_eq!(run.attributes("example_note.a")["revision"], 3);
    run.nothing_to_do();
    // An import block, and what is not there.
    fs::write(run.dir.join("notes/b.json"), r#"{"text":"one","format":"plain","revision":4}"#).unwrap();
    let import = "import {\n  to = example_note.b\n  id = \"b\"\n}\n";
    run.config(&format!("{}{}{import}", note("a"), note("b")));
    assert!(run.apply().ok().contains("1 imported"));
    assert_eq!(run.attributes("example_note.b")["revision"], 4);
    run.nothing_to_do();
    // By its identity.
    fs::write(run.dir.join("notes/d.json"), r#"{"text":"one","format":"plain","revision":5}"#).unwrap();
    let import = "import {\n  to = example_note.d\n  identity = { name = \"d\" }\n}\n";
    run.config(&format!("{}{}{}{import}", note("a"), note("b"), note("d")));
    assert!(run.apply().ok().contains("1 imported"));
    assert_eq!(run.attributes("example_note.d")["revision"], 5);
    run.config(&note("c"));
    run.tofu(&["import", "-no-color", "example_note.c", "c"]).fails("Cannot import non-existent remote object");
    // Without support for it.
    run.config("resource \"example_memo\" \"m\" {\n  name = \"m\"\n  text = \"t\"\n}\n");
    run.tofu(&["import", "-no-color", "example_memo.m", "m"]).fails("Import not supported");
}

#[test]
fn secrets_stay_out_of_plan_and_state() {
    let Some(mut run) = Run::new("secrets") else { return };
    run.env.insert("TF_LOG".into(), "TRACE".into());
    run.env.insert("TF_LOG_PATH".into(), run.dir.join("trace.log").display().to_string());
    let config = |version: u32, name: &str| {
        run.config(&format!(
            r#"
            ephemeral "example_token" "t" {{ name = "{name}" }}
            resource "example_note" "a" {{
              name             = "a"
              text             = "one"
              password         = ephemeral.example_token.t.token
              password_version = {version}
              wait             = 1500
            }}
            "#
        ));
    };
    config(1, "eve");
    run.tofu(&["plan", "-no-color", "-out=saved"]).ok();
    run.tofu(&["apply", "-no-color", "saved"]).ok();
    // The provider got it, and nobody else.
    assert_eq!(run.note("a")["password"], "token-of-eve");
    assert!(run.attributes("example_note.a")["password"].is_null());
    let shown = run.tofu(&["show", "-json", "saved"]).ok();
    assert!(!shown.contains("token-of-eve") && !run.wrote("token-of-eve"));
    // It was closed as often as opened, and renewed while the note was written.
    let log = run.log();
    let count = |what: &str| log.lines().filter(|line| line.starts_with(what)).count();
    assert!(count("opened") >= 2 && count("opened") == count("closed") && count("renewed") >= 1, "{log}");
    // Another value alone changes nothing; another version sets it.
    config(1, "mallory");
    run.nothing_to_do();
    config(2, "mallory");
    run.apply().ok();
    assert_eq!(run.note("a")["password"], "token-of-mallory");
    assert!(!run.wrote("token-of-"));
    // Without a version the provider's own rule refuses it, at its line.
    run.config("resource \"example_note\" \"a\" {\n  name = \"a\"\n  text = \"x\"\n  password = \"hunter2\"\n}\n");
    let text = run.plan().fails("Without password_version a new password would never be set.");
    assert!(text.contains("password = ") || text.contains("password ="), "{text}");
}

#[test]
fn failures_say_what_and_where() {
    let Some(run) = Run::new("failures") else { return };
    let note = |more: &str| run.config(&format!("resource \"example_note\" \"a\" {{\n  name = \"a\"\n{more}\n}}\n"));
    note("  text = \"x\"\n  format = \"word\"");
    let text = run.plan().fails("The attribute \"format\" must be one of: plain, markdown.");
    assert!(text.contains("format = \"word\""), "{text}");
    // Already there: found when applying, at the line of the name.
    fs::write(run.dir.join("notes/a.json"), "{}").unwrap();
    note("  text = \"x\"");
    let text = run.apply().fails("There is a note \"a\" already.");
    assert!(text.contains("name = \"a\""), "{text}");
    fs::remove_file(run.dir.join("notes/a.json")).unwrap();
    // Made, but not to the end: in the state, tainted.
    note("  text = \"break after writing\"");
    run.apply().fails("The note is there, what follows is not.");
    assert_eq!(run.state()["resources"][0]["instances"][0]["status"], "tainted");
    assert_eq!(run.attributes("example_note.a")["id"], "note:a");
    note("  text = \"empty\"");
    let text = run.apply().ok();
    assert!(text.contains("1 destroyed") && text.contains("The note \"a\" is about nothing."), "{text}");
    // A failed update keeps the state before it.
    note("  text = \"break after writing\"");
    run.apply().fails("The note is there");
    assert_eq!(run.attributes("example_note.a")["text"], "break after writing");
    // A crash is an error like others, and says nothing of what it was about.
    note("  text = \"crash\"\n  password = \"hunter2\"\n  password_version = 1");
    let text = run.apply().fails("the provider crashed; this is a bug in it");
    assert!(!text.contains("hunter2"), "{text}");
    // The provider's own configuration.
    let config = fs::read_to_string(run.dir.join("main.tf")).unwrap().replace("/notes", "/nowhere");
    fs::write(run.dir.join("main.tf"), config).unwrap();
    let text = run.plan().fails("The notes need an existing one.");
    assert!(text.contains("directory = \""), "{text}");
}

#[test]
fn a_directory_known_only_after_the_apply() {
    let Some(run) = Run::new("unknown") else { return };
    run.config("");
    let main = fs::read_to_string(run.dir.join("main.tf")).unwrap();
    let main = main.replace("${path.module}/notes", "${terraform_data.dir.output}");
    let dir = text(&run.dir.join("notes"));
    let resources = format!(
        "resource \"terraform_data\" \"dir\" {{ input = \"{dir}\" }}\n\
         resource \"example_note\" \"a\" {{\n  name = \"a\"\n  text = \"x\"\n}}\n"
    );
    fs::write(run.dir.join("main.tf"), main + &resources).unwrap();
    // New resources need no client to be planned.
    assert!(run.apply().ok().contains("2 added"));
    assert!(run.dir.join("notes/a.json").exists());
}

#[test]
fn many_at_once() {
    let Some(run) = Run::new("many") else { return };
    run.config(
        "resource \"example_note\" \"a\" {\n  count = 30\n  name = \"n${count.index}\"\n  text = \"x\"\n  wait = 1000\n}\n",
    );
    let started = Instant::now();
    run.tofu(&["apply", "-auto-approve", "-no-color", "-parallelism=30"]).ok();
    assert!(started.elapsed() < Duration::from_secs(15), "one after the other: {:?}", started.elapsed());
    run.nothing_to_do();
}

#[test]
fn a_large_value() {
    let Some(run) = Run::new("large") else { return };
    // Larger than any window of HTTP/2 and than one frame, both ways.
    fs::write(run.dir.join("big"), "0123456789abcdef".repeat(1 << 16)).unwrap();
    run.config("resource \"example_note\" \"a\" {\n  name = \"a\"\n  text = join(\"\", [for i in range(8) : file(\"big\")])\n}\n");
    run.apply().ok();
    assert_eq!(run.note("a")["text"].as_str().unwrap().len(), 8 << 20);
    run.nothing_to_do();
}

#[test]
fn old_states() {
    let Some(run) = Run::new("old") else { return };
    run.config("resource \"example_note\" \"a\" {\n  name = \"a\"\n  text = \"one\"\n}\n");
    run.apply().ok();
    let path = run.dir.join("terraform.tfstate");
    let with = |version: u32, change: fn(&mut serde_json::Map<String, Json>)| {
        let mut state = run.state();
        state["serial"] = json!(state["serial"].as_u64().unwrap() + 1);
        let instance = &mut state["resources"][0]["instances"][0];
        instance["schema_version"] = json!(version);
        change(instance["attributes"].as_object_mut().unwrap());
        fs::write(&path, state.to_string()).unwrap();
    };
    with(0, |attributes| {
        let text = attributes.remove("text").unwrap();
        attributes.insert("content".into(), text);
    });
    run.nothing_to_do();
    // Of the same version: what the schema has no longer is passed over.
    with(1, |attributes| {
        attributes.remove("content");
        attributes.insert("text".into(), json!("one"));
        attributes.insert("gone".into(), json!([1]));
    });
    run.nothing_to_do();
    with(2, |_| ());
    run.plan().fails("newer");
}

#[test]
fn a_memo_becomes_a_note() {
    let Some(run) = Run::new("moved") else { return };
    run.config("resource \"example_memo\" \"m\" {\n  name = \"m\"\n  text = \"t\"\n  title = \"x\"\n}\n");
    let text = run.apply().ok();
    assert!(text.contains("Use `text`.") && text.contains("Use `example_note`."), "{text}");
    run.config(
        "resource \"example_note\" \"n\" {\n  name = \"m\"\n  text = \"t\"\n}\n\
         moved {\n  from = example_memo.m\n  to = example_note.n\n}\n",
    );
    let text = run.apply().ok();
    assert!(text.contains("0 added, 0 changed, 0 destroyed"), "{text}");
    assert_eq!(run.attributes("example_note.n")["id"], "note:m");
    run.config(
        "resource \"example_memo\" \"m\" {\n  name = \"m\"\n  text = \"t\"\n}\n\
         moved {\n  from = example_note.n\n  to = example_memo.m\n}\n",
    );
    run.plan().fails("The state of a example_note does not become that of a example_memo.");
}

#[test]
fn without_tls() {
    let Some(mut run) = Run::new("plain") else { return };
    run.env.insert("TF_DISABLE_PLUGIN_TLS".into(), "1".into());
    run.config("resource \"example_note\" \"a\" {\n  name = \"a\"\n  text = \"x\"\n}\n").apply().ok();
}

/// As it is installed: from a zip in a mirror, with `tofu init` and the lock file.
#[test]
fn installed_from_a_mirror() {
    let Some(run) = Run::new("mirror") else { return };
    let platform = format!(
        "{}_{}",
        if cfg!(target_os = "macos") { "darwin" } else { std::env::consts::OS },
        if cfg!(target_arch = "aarch64") { "arm64" } else { "amd64" }
    );
    let package = run.dir.join(format!("mirror/{ADDRESS}/1.2.3/{platform}"));
    fs::create_dir_all(&package).unwrap();
    let name = format!("terraform-provider-example_v1.2.3{}", std::env::consts::EXE_SUFFIX);
    fs::copy(PROVIDER, package.join(name)).unwrap();
    let mirror = text(&run.dir.join("mirror"));
    fs::write(
        run.dir.join("tofurc"),
        format!("provider_installation {{\n  filesystem_mirror {{ path = \"{mirror}\" }}\n}}\n"),
    )
    .unwrap();
    run.config("resource \"example_note\" \"a\" {\n  name = \"a\"\n  text = \"x\"\n}\n");
    let text = run.tofu(&["init", "-no-color"]).ok();
    assert!(text.contains("Installed kernoid/example v1.2.3"), "{text}");
    run.apply().ok();
    run.nothing_to_do();
}

#[test]
fn started_by_hand() {
    let output = Command::new(PROVIDER).env_remove("TF_PLUGIN_MAGIC_COOKIE").output().unwrap();
    assert!(!output.status.success() && output.stdout.is_empty());
    assert!(String::from_utf8(output.stderr).unwrap().contains("a provider for OpenTofu"));
    let output = Command::new(PROVIDER).arg("--version").output().unwrap();
    assert!(!output.status.success());
}

/// What needs Ctrl-C, which Windows has no program for.
#[cfg(unix)]
mod unix {
    use std::{
        io::{BufRead, BufReader},
        process::{Child, Stdio},
    };

    use super::*;

    #[test]
    fn cancelling() {
        let Some(run) = Run::new("cancel") else { return };
        run.config("resource \"example_note\" \"a\" {\n  name = \"a\"\n  text = \"x\"\n  wait = 60000\n}\n");
        let mut child = run
            .command(&["apply", "-auto-approve", "-no-color"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        wait_for(&mut child, || run.log().contains("waiting for a"));
        let started = Instant::now();
        assert!(Command::new("kill").args(["-INT", &child.id().to_string()]).status().unwrap().success());
        assert!(!child.wait().unwrap().success());
        assert!(started.elapsed() < Duration::from_secs(20), "it waited");
        assert!(run.log().contains("cancelled a") && !run.dir.join("notes/a.json").exists());
    }

    fn wait_for(child: &mut Child, condition: impl Fn() -> bool) {
        let started = Instant::now();
        while !condition() {
            assert!(child.try_wait().unwrap().is_none(), "it ended");
            assert!(started.elapsed() < Duration::from_secs(30), "it takes too long");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// A process that does not outlive its test.
    struct Ends(Child);

    impl Drop for Ends {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn attached() {
        let Some(mut run) = Run::new("attached") else { return };
        let mut command = Command::new(PROVIDER);
        let mut provider = Ends(command.arg("--attach").current_dir(&run.dir).stdout(Stdio::piped()).spawn().unwrap());
        let mut line = String::new();
        BufReader::new(provider.0.stdout.take().unwrap()).read_line(&mut line).unwrap();
        let (name, value) = line.trim().split_once('=').unwrap();
        run.env.insert(name.into(), value.trim_matches('\'').into());
        run.config("resource \"example_note\" \"a\" {\n  name = \"a\"\n  text = \"x\"\n}\n").apply().ok();
        // The same process, still there.
        run.nothing_to_do();
        assert!(provider.0.try_wait().unwrap().is_none());
        assert!(Command::new("kill").args(["-INT", &provider.0.id().to_string()]).status().unwrap().success());
        assert!(provider.0.wait().unwrap().success());
    }
}
