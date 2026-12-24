// SPDX-License-Identifier: MIT
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
};

use super::*;

#[test]
fn the_schemas_are_sound() {
    assert_eq!(plugin().problems(), Vec::<String>::new());
}

fn none(_: &str) -> Option<String> {
    None
}

#[test]
fn settings() {
    let url = || Object::new().with("url", "https://example.org/");
    let secret = "kss1.hidden";
    let written = url().with("client_id", "id").with("client_secret", secret);
    let made = client(&written, none).unwrap();
    assert!(!format!("{made:?}").contains("hidden"), "{made:?}");
    client(&url().with("token", secret), none).unwrap();
    let environment = |login: &'static [&'static str]| {
        move |name: &str| match name {
            "KERNOID_URL" => Some("http://localhost:1".to_owned()),
            "KERNOID_TENANT" => Some(String::new()),
            name => login.contains(&name).then(|| "x".to_owned()),
        }
    };
    client(&Object::new(), environment(&["KERNOID_CLIENT_ID", "KERNOID_CLIENT_SECRET"])).unwrap();
    client(&Object::new(), environment(&["KERNOID_TOKEN"])).unwrap();
    client(&Object::new().with("token", secret), environment(&["KERNOID_CLIENT_ID", "KERNOID_CLIENT_SECRET"])).unwrap();
    for (config, at) in [
        (Object::new().with("token", secret), "url"),
        (url(), "client_id"),
        (url().with("client_id", "id"), "client_secret"),
        (url().with("client_secret", secret), "client_id"),
        (written.with("token", secret), "token"),
        (Object::new().with("url", "http://example.org").with("token", secret), "url"),
    ] {
        let error = client(&config, none).unwrap_err();
        assert_eq!(error.diagnostics[0].path, Some(Path::attribute(at)));
        assert!(!error.to_string().contains("hidden"));
    }
}

#[test]
fn where_a_login_may_go() {
    let safe = |url: &str| Url::parse(url).is_ok_and(|url| is_safe(&url));
    for url in
        ["https://a.example", "https://a.example:8443/x", "http://localhost", "http://a.localhost:1/", "http://[::1]:1"]
    {
        assert!(safe(url), "{url}");
    }
    for url in [
        "",
        "a.example",
        "https://",
        "http://a.example",
        "http://localhost.example",
        "https://u:p@a.example",
        "http://localhost@a.example",
        "ftp://localhost",
        "http://127.0.0.1.example",
        "https://a.example/?x",
        "https://a.example/#x",
    ] {
        assert!(!safe(url), "{url}");
    }
}

/// What the id of an import is made of, beside the tenant.
const IMPORTS: &[(&str, &str)] = &[
    ("account", "id"),
    ("account_quota", "account>/<service"),
    ("application", "id"),
    ("collection_share", "account>/<collection>/<principal_kind>/<principal"),
    ("consent_text", "name"),
    ("credential_issuer", ""),
    ("credential_purpose", "id"),
    ("credential_type", "id"),
    ("domain", "domain"),
    ("domain_verification", "domain"),
    ("drive", "id"),
    ("drive_folder", "drive>/<id"),
    ("drive_share", "drive>/<principal_kind>/<principal"),
    ("encryption_policy", ""),
    ("group", "id"),
    ("group_membership", "group>/<account"),
    ("hold", "id"),
    ("identity_provider", "id"),
    ("language", ""),
    ("limit", "meter>/<scope"),
    ("login_policy", ""),
    ("mail_share", "account>/<principal_kind>/<principal"),
    ("mfa_policy", ""),
    ("notification_default", "program>/<kind"),
    ("own_requests_policy", ""),
    ("privacy_periods", ""),
    ("project", "id"),
    ("project_authorization", "project>/<role>/<principal_kind>/<principal"),
    ("project_grant", "project>/<granted_tenant"),
    ("project_role", "project>/<key"),
    ("quota", "service"),
    ("registration_policy", ""),
    ("retention_rule", "kind"),
    ("role", "name"),
    ("role_assignment", "role>/<principal_kind>/<principal"),
    ("service_account", "id"),
    ("service_policy", "service"),
    ("shared_mailbox", "id"),
    ("sieve_script", "account>/<name"),
    ("tenant_module", "module"),
    ("tenant_service", "service"),
    ("webhook", "id"),
];

fn import(name: &str) -> String {
    let id = match name {
        "service_account_secret" | "scim_token" => return String::new(),
        "instance" | "tenant" | "instance_webhook" | "credential_trust" => {
            "The id is the object's alone: `<id>`.".to_owned()
        }
        "instance_domain" => "The id is the host: `<domain>`.".to_owned(),
        "instance_role" => "The id is the role's name: `<name>`.".to_owned(),
        "instance_role_assignment" => "The id is `<role>/<principal_kind>/<principal>`.".to_owned(),
        name => match IMPORTS.iter().find(|(of, _)| *of == name).expect("how it is imported").1 {
            "" => "The id is the tenant's: `<tenant>`.".to_owned(),
            keys => format!(
                "The id is `<tenant>/<{keys}>`. Without the tenant and its slash it is the provider's `tenant`, else the \
                 tenant of the login."
            ),
        },
    };
    let also = if name == "drive_share" {
        " A share of a folder has `#<node>` after it."
    } else if name == "mail_share" {
        " A share of one mailbox has `#<mailbox>` after it."
    } else {
        " OpenTofu can also import it by its identity, with the same parts as attributes."
    };
    format!("\n## Import\n\n{id}{also}\n\n```hcl\nimport {{\n  to = kernoid_{name}.example\n  id = \"…\"\n}}\n```\n")
}

/// Every page of the registry comes from the schemas and `examples/pages/`. `UPDATE_PAGES=1 cargo test` writes them.
#[test]
fn the_pages_are_up_to_date() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let example = |name: &str| {
        let text = fs::read_to_string(root.join("examples/pages").join(format!("{name}.tf"))).expect(name);
        text.replace("\r\n", "\n").split_once('\n').expect("a licence, then the example").1.trim().to_owned()
    };
    let plugin = plugin();
    let (provider, [resources, data_sources, ephemerals]) = plugin.described();
    let mut pages = BTreeMap::new();
    let notes = fs::read_to_string(root.join("provider/index.md")).unwrap().replace("\r\n", "\n");
    let page = format!(
        "# kernoid provider\n\n{}\n\n```hcl\n{}\n```\n\n{}\n{}",
        provider.description(),
        example("provider"),
        notes.split_once("-->\n").expect("a licence, then the notes").1.trim(),
        provider.reference().replace("## Optional", "\n## Configuration"),
    );
    pages.insert("index.md".to_owned(), page);
    for (kind, title, folder, schemas) in [
        ("resource", "Resource", "resources", resources),
        ("data", "Data source", "data-sources", data_sources),
        ("ephemeral", "Ephemeral resource", "ephemeral-resources", ephemerals),
    ] {
        for (full, schema) in schemas {
            let name = full.strip_prefix("kernoid_").expect("its prefix");
            let page = format!(
                "# {title} {full}\n\n{}\n\n## Example\n\n```hcl\n{}\n```\n\n{}{}",
                schema.description(),
                example(&format!("{kind}_{name}")),
                schema.reference(),
                if kind == "resource" { import(name) } else { String::new() },
            );
            pages.insert(format!("{folder}/{name}.md"), page);
        }
    }
    let docs = root.join("docs");
    let mut there = BTreeSet::new();
    for folder in ["resources", "data-sources", "ephemeral-resources"] {
        for file in fs::read_dir(docs.join(folder)).into_iter().flatten() {
            there.insert(format!("{folder}/{}", file.unwrap().file_name().to_string_lossy()));
        }
    }
    let superfluous: Vec<_> = there.iter().filter(|name| !pages.contains_key(*name)).collect();
    assert!(superfluous.is_empty(), "pages of nothing: {superfluous:?}");
    let update = std::env::var_os("UPDATE_PAGES").is_some();
    for (name, page) in pages {
        let path = docs.join(&name);
        if update {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, &page).unwrap();
        }
        let there = fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        assert!(
            there == page,
            "docs/{name} is not up to date: UPDATE_PAGES=1 cargo test -p terraform-provider-kernoid"
        );
    }
}

const ID: &str = "01a29f3a-866a-7538-b80a-ba7eca9b69ae";

#[test]
fn ids_of_imports() {
    let import = |id: &str, keys: &[&str]| common::import(kernoid_tofu::Import::Id(id.to_owned()), keys);
    let state = import(&format!("{ID}/a/b"), &["group", "account"]).unwrap().attributes;
    assert_eq!(state, Object::new().with("tenant", ID).with("group", "a").with("account", "b"));
    assert_eq!(import("a/b", &["group", "account"]).unwrap().attributes.get::<String>("group").unwrap(), "a");
    assert_eq!(import(ID, &[]).unwrap().attributes, Object::new().with("tenant", ID));
    for (id, keys) in [("", &["id"][..]), ("a/b/c", &["id"]), ("t/a", &["id"]), ("a/", &["group", "account"])] {
        assert!(import(id, keys).is_err(), "{id}");
    }
}

#[test]
fn values_kernoid_would_write_in_another_way_are_refused() {
    let good = |check: fn(&kernoid_tofu::Value) -> common::Checked, text: &str| check(&text.into()).is_ok();
    assert!(good(common::is_domain, "xn--bcher-kva.example"));
    for name in ["Example.org", "example", "bücher.example", "example.org.", "-a.example", ""] {
        assert!(!good(common::is_domain, name), "{name}");
    }
    assert!(good(common::is_address, "a@example.org") && !good(common::is_address, "A@example.org"));
    assert!(good(common::is_name, "A name") && !good(common::is_name, " A name") && !good(common::is_name, ""));
}
