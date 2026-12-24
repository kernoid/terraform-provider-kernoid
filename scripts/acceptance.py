#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Runs the provider with the real OpenTofu against a real kernoid, which it starts itself on an empty database:
#
#   TOFU=… DATABASE_URL=postgres://… scripts/acceptance.py --kernoid <program> [--provider <program>] [--keep]
#
# It creates everything of tests/acceptance/, plans again, changes, imports, meets changes made elsewhere, loses
# answers on the way, is refused, and destroys. After every apply a second plan has to be empty; no secret may be in
# a state, a plan or a log. Needs Python 3.11, openssl, and kernoid 0.10 or later. The database must be empty; the
# script leaves it full. For a look afterwards, --keep keeps the working directory.
import argparse
import base64
import contextlib
import http.server
import json
import os
import pathlib
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parent.parent
HOST = "id.localhost"
PASSWORD = "correct-horse-battery-staple-41"
SECRET = "S3cr3t-of-the-app-0123456789-abcdefghij"
SECRET2 = "Another-s3cret-9876543210-klmnopqrstuv"
SIGNING = "whsec_" + base64.b64encode(os.urandom(32)).decode()
SIGNING2 = "whsec_" + base64.b64encode(os.urandom(32)).decode()


def check(condition, what):
    if not condition:
        raise SystemExit(f"FAILED: {what}")


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def openssl(*args, stdin=None):
    done = subprocess.run(["openssl", *args], input=stdin, capture_output=True)
    check(done.returncode == 0, f"openssl {args[0]}: {done.stderr.decode()}")
    return done.stdout


class Kernoid:
    """A server of our own, set up with `kernoid bootstrap`."""

    def __init__(self, program, database, work, port):
        self.program, self.work, self.port = program, work, port or free_port()
        self.url = f"http://{HOST}:{self.port}"
        self.config = work / "kernoid.toml"
        self.config.write_text(f"""
roles = ["api", "worker"]
[http]
listen = "127.0.0.1:{self.port}"
public_scheme = "http"
public_port = {self.port}
[database]
url = "{database}"
migrate_url = "{database}"
[blob]
kind = "memory"
[encryption]
main_key = "{openssl("rand", "-hex", "32").decode().strip()}"
[smtp]
hostname = "mail.localhost"
[services]
relay = true
[relay]
domains = ["kernoid"]
[modules.jitsi]
enabled = true
url = "https://meet.example"
app_id = "kernoid"
app_secret = "{openssl("rand", "-hex", "32").decode().strip()}"
""")
        self.cli("migrate")
        made = json.loads(self.cli("bootstrap", "--host", HOST, "--domain", "home.test", "--administrator",
                                   "admin@home.test", "--service-account", "tofu", "--json"))
        self.home, self.account = made["tenant"], made["service_account"]
        self.instance, self.secret = made["instance"], made["service_secret"]["secret"]
        self.log = open(work / "kernoid.log", "wb")
        self.server = subprocess.Popen([program, "--config", self.config, "serve"], stdout=self.log, stderr=self.log)
        for _ in range(120):
            with contextlib.suppress(OSError):
                urllib.request.urlopen(f"http://127.0.0.1:{self.port}/readyz").close()
                break
            check(self.server.poll() is None, f"kernoid ended: {(work / 'kernoid.log').read_text()[-2000:]}")
            time.sleep(0.5)
        else:
            raise SystemExit("FAILED: kernoid did not get ready")
        self.token = self.login(self.account, self.secret)

    def cli(self, *args):
        done = subprocess.run([self.program, "--config", self.config, *args], capture_output=True, text=True)
        check(done.returncode == 0, f"kernoid {args[0]}: {done.stderr}")
        return done.stdout

    def request(self, method, path, body=None, headers=None):
        data = body if body is None or isinstance(body, bytes) else json.dumps(body).encode()
        request = urllib.request.Request(f"http://127.0.0.1:{self.port}{path}", data, method=method)
        request.add_header("host", f"{HOST}:{self.port}")
        if data and not isinstance(body, bytes):
            request.add_header("content-type", "application/json")
        for name, value in (headers or {}).items():
            request.add_header(name, value)
        try:
            with urllib.request.urlopen(request) as answer:
                text = answer.read()
                return answer.status, json.loads(text) if text else None
        except urllib.error.HTTPError as error:
            return error.code, error.read().decode()

    def login(self, client, secret, path="/oauth/v2/token", **form):
        form = form or {"grant_type": "client_credentials", "scope": "urn:kernoid:admin"}
        basic = base64.b64encode(f"{client}:{secret}".encode()).decode()
        status, answer = self.request("POST", path, urllib.parse.urlencode(form).encode(), {
            "authorization": f"Basic {basic}", "content-type": "application/x-www-form-urlencoded"})
        return answer["access_token"] if status == 200 and "access_token" in answer else (status, answer)

    def admin(self, method, path, body=None, tenant=None):
        headers = {"authorization": f"Bearer {self.token}"}
        if tenant:
            headers["kernoid-tenant"] = tenant
        status, answer = self.request(method, path, body, headers)
        check(status < 300, f"{method} {path}: {status} {answer}")
        return answer

    def stop(self):
        self.server.terminate()
        self.server.wait(30)
        self.log.close()


class Lossy:
    """A way to the server that loses the answer to the first POST to every path, after the server has done it."""

    def __init__(self, port):
        lossy = self
        self.lost, self.seen = 0, set()

        class Handler(http.server.BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def pass_on(self):
                body = self.rfile.read(int(self.headers.get("content-length") or 0))
                request = urllib.request.Request(f"http://127.0.0.1:{port}{self.path}", body or None, method=self.command)
                for name, value in self.headers.items():
                    if name.lower() not in ("connection", "content-length", "accept-encoding"):
                        request.add_header(name, value)
                try:
                    answer = urllib.request.urlopen(request)
                except urllib.error.HTTPError as error:
                    answer = error
                text = answer.read()
                if self.headers.get("idempotency-key") and self.path not in lossy.seen:
                    lossy.seen.add(self.path)
                    lossy.lost += 1
                    self.close_connection = True
                    self.connection.close()
                    return
                self.send_response(answer.status)
                for name, value in answer.headers.items():
                    if name.lower() not in ("connection", "transfer-encoding", "content-length", "date"):
                        self.send_header(name, value)
                if answer.status != 204:
                    self.send_header("content-length", str(len(text)))
                self.end_headers()
                self.wfile.write(text)

            do_GET = do_POST = do_PUT = do_PATCH = do_DELETE = pass_on

            def log_message(self, *_):
                pass

        class Server(http.server.ThreadingHTTPServer):
            def handle_error(self, *_):
                pass

        self.server = Server(("127.0.0.1", 0), Handler)
        self.url = f"http://{HOST}:{self.server.server_address[1]}"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()


class Tofu:
    """A working directory with a configuration."""

    def __init__(self, program, provider, work, name, kernoid, config, variables=None, url=None):
        self.program, self.dir = program, work / name
        if isinstance(config, str):
            self.dir.mkdir()
            head = 'terraform {\n  required_providers {\n    kernoid = { source = "kernoid/kernoid" }\n  }\n}\n'
            (self.dir / "main.tf").write_text(head + config)
        else:
            shutil.copytree(config, self.dir)
        overrides = f'provider_installation {{\n  dev_overrides {{ "kernoid/kernoid" = "{provider.parent}" }}\n  direct {{}}\n}}\n'
        (self.dir / "tofurc").write_text(overrides)
        keep = {name: os.environ[name] for name in ("PATH", "HOME", "TMPDIR", "SYSTEMROOT") if name in os.environ}
        self.env = keep | {"TF_CLI_CONFIG_FILE": str(self.dir / "tofurc"), "TF_IN_AUTOMATION": "1", "TF_CLI_ARGS": "-no-color",
                           "TF_LOG": "TRACE", "TF_LOG_PATH": str(self.dir / "log"), "KERNOID_URL": url or kernoid.url,
                           "KERNOID_CLIENT_ID": kernoid.account, "KERNOID_CLIENT_SECRET": kernoid.secret}
        self.env |= {f"TF_VAR_{name}": value for name, value in (variables or {}).items()}

    def run(self, *args, codes=(0,)):
        done = subprocess.run([self.program, *args], cwd=self.dir, env=self.env, capture_output=True, text=True)
        self.said = done.stdout + done.stderr
        check(done.returncode in codes, f"{self.dir.name}: tofu {' '.join(args)} ended with {done.returncode}\n{self.said[-4000:]}")
        return done

    def plan(self, *args):
        """What a plan would do: address -> actions; the plan itself is kept for `apply_plan`."""
        self.run("plan", "-input=false", "-out=plan", *args)
        shown = self.run("show", "-json", "plan").stdout
        (self.dir / "plan.json").write_text(shown)
        self.changes = {change["address"]: change["change"] for change in json.loads(shown).get("resource_changes", [])}
        return {address: change["actions"] for address, change in self.changes.items()
                if change["actions"] not in (["no-op"], ["read"])}

    def apply(self, *args):
        self.run("apply", "-input=false", "-auto-approve", *args)

    def settled(self, *args):
        """A plan has nothing to do."""
        plan = self.plan(*args)
        check(plan == {}, f"{self.dir.name}: a second plan would still {plan}")
        self.run("plan", "-input=false", "-detailed-exitcode", *args)

    def fails(self, *expected, command=("apply", "-input=false", "-auto-approve")):
        """An apply or plan is refused, and says why and where."""
        self.run(*command, codes=(1,))
        flat = " ".join(self.said.replace("│", " ").split())
        for text in expected:
            check(text in flat, f"{self.dir.name}: the error does not say {text!r}:\n{self.said}")

    def state(self):
        shown = json.loads(self.run("show", "-json").stdout).get("values", {})
        return {resource["address"]: resource["values"] for resource in shown.get("root_module", {}).get("resources", [])
                if resource["mode"] == "managed"}


def in_place(plan, but=()):
    """All changes of a plan are updates."""
    wrong = {address: actions for address, actions in plan.items() if actions != ["update"] and address not in but}
    check(not wrong, f"not changed in place: {wrong}")


def only(plan, **expected):
    expected = {name.replace("__", "."): actions.split() for name, actions in expected.items()}
    check(plan == expected, f"the plan is {plan}, not {expected}")


# What is told once, when it is made, and so cannot be imported.
SECRETS_ONCE = ("kernoid_service_account_secret", "kernoid_scim_token")


def import_blocks(state):
    """How each resource of the main configuration is imported, by its id."""
    keys = {
        "kernoid_domain": ["domain"], "kernoid_domain_verification": ["domain"], "kernoid_role": ["name"],
        "kernoid_login_policy": [], "kernoid_mfa_policy": [], "kernoid_registration_policy": [],
        "kernoid_service_policy": ["service"], "kernoid_tenant_service": ["service"],
        "kernoid_group_membership": ["group", "account"],
        "kernoid_role_assignment": ["role", "principal_kind", "principal"],
        "kernoid_project_role": ["project", "key"],
        "kernoid_project_authorization": ["project", "role", "principal_kind", "principal"],
        "kernoid_project_grant": ["project", "granted_tenant"],
        "kernoid_drive_share": ["drive", "principal_kind", "principal"],
        "kernoid_tenant_module": ["module"], "kernoid_language": [], "kernoid_quota": ["service"],
        "kernoid_account_quota": ["account", "service"], "kernoid_encryption_policy": [],
        "kernoid_notification_default": ["program", "kind"], "kernoid_limit": ["meter", "scope"],
        "kernoid_retention_rule": ["kind"], "kernoid_privacy_periods": [], "kernoid_own_requests_policy": [],
        "kernoid_consent_text": ["name"], "kernoid_mail_share": ["account", "principal_kind", "principal"],
        "kernoid_sieve_script": ["account", "name"], "kernoid_credential_issuer": [],
        "kernoid_collection_share": ["account", "collection", "principal_kind", "principal"],
        "kernoid_drive_folder": ["drive", "id"], "kernoid_instance_domain": ["domain"], "kernoid_instance_role": ["name"],
        "kernoid_instance_role_assignment": ["role", "principal_kind", "principal"],
    }
    blocks = []
    for address, values in state.items():
        kind = address.split(".")[0]
        if kind in SECRETS_ONCE:
            continue
        tenant = [values["tenant"]] if "tenant" in values else []
        names = "/".join(tenant + [values[key] for key in keys.get(kind, ["id"])])
        if values.get("node"):
            names += f"#{values['node']}"
        blocks.append(f'import {{\n  to = {address}\n  id = "{names}"\n}}\n')
    return "".join(blocks)


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("--kernoid", required=True, type=pathlib.Path)
    arguments.add_argument("--provider", type=pathlib.Path)
    arguments.add_argument("--port", type=int, help="of the server; else a free one")
    arguments.add_argument("--keep", action="store_true")
    options = arguments.parse_args()
    target = pathlib.Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "target")
    provider = (options.provider or target / "debug" / "terraform-provider-kernoid").resolve()
    check(provider.exists(), f"there is no {provider}: cargo build -p terraform-provider-kernoid")
    tofu = os.environ.get("TOFU") or shutil.which("tofu") or sys.exit("no tofu: set TOFU")
    work = pathlib.Path(tempfile.mkdtemp(prefix="kernoid-tofu-"))
    kernoid = None
    try:
        kernoid = Kernoid(options.kernoid.resolve(), os.environ["DATABASE_URL"], work, options.port)
        def make(name, config, variables=None, url=None):
            return Tofu(tofu, provider, work, name, kernoid, config, variables, url)

        for part in (everything, one_way_to_tenants, lost_answers, for_good, refusals, pages, example, installation):
            part(kernoid, make, work)
        print("the provider works with OpenTofu against kernoid")
    finally:
        if kernoid:
            kernoid.stop()
        if options.keep:
            print(f"kept: {work}")
        else:
            shutil.rmtree(work)


def step(text):
    print(f"- {text}", flush=True)


def no_secrets(kernoid, *runs):
    """Nothing OpenTofu has written holds a secret in the clear, nor does its log."""
    secrets = [PASSWORD, SECRET, SECRET2, SIGNING, SIGNING2, kernoid.secret, "ksa1.", "kss1.", "kscim1."]
    for run in runs:
        for file in run.dir.iterdir():
            if file.is_dir() or file.suffix in (".tf", ".pem"):
                continue
            content = file.read_bytes()
            for secret in secrets:
                check(secret.encode() not in content, f"{run.dir.name}/{file.name} has a secret ({secret[:5]}…)")


def everything(kernoid, make, work):
    key, public = work / "private.pem", work / "public.pem"
    openssl("genrsa", "-out", key, "2048")
    openssl("rsa", "-in", key, "-pubout", "-out", public)
    authority = work / "authority.cnf"
    authority.write_text("[req]\ndistinguished_name = name\nx509_extensions = ca\n[name]\n[ca]\n"
                         "basicConstraints = critical, CA:TRUE\nkeyUsage = critical, keyCertSign, digitalSignature\n")
    openssl("req", "-new", "-x509", "-key", key, "-subj", "/CN=idp", "-days", "30", "-out", work / "cert.pem",
            "-config", authority)
    variables = {"public_key": public.read_text(), "certificate": (work / "cert.pem").read_text(), "password": PASSWORD,
                 "client_secret": SECRET, "webhook_secret": SIGNING}
    run = make("main", ROOT / "tests" / "acceptance", variables)

    step("create everything")
    plan = run.plan()
    check(set(map(tuple, plan.values())) == {("create",)}, f"a first plan only creates: {plan}")
    run.run("apply", "-input=false", "plan")
    first = run.state()
    check(len(first) == len(plan), "everything planned is in the state")
    found = json.loads(run.run("output", "-json", "found").stdout)
    check(all(found.values()), f"the data sources find what was made: {found}")
    run.settled()

    step("what was made works")
    tenant, server = first["kernoid_tenant.acme"]["id"], first["kernoid_application.server"]["id"]
    def app_login(secret):
        return kernoid.login(server, secret, "/oauth/v2/introspect", token="x")[0]
    check(app_login(SECRET) == 200, "the application logs in with its secret")
    encrypted = base64.b64decode(run.run("output", "-raw", "secret").stdout)
    options = ["-pkeyopt", "rsa_padding_mode:oaep", "-pkeyopt", "rsa_oaep_md:sha256", "-pkeyopt", "rsa_mgf1_md:sha256"]
    secret = openssl("pkeyutl", "-decrypt", "-inkey", key, *options, stdin=encrypted).decode()
    token = openssl("pkeyutl", "-decrypt", "-inkey", key, *options,
                    stdin=base64.b64decode(run.run("output", "-raw", "token").stdout)).decode()
    endpoint = urllib.parse.urlsplit(run.run("output", "-raw", "scim_endpoint").stdout)
    check(endpoint.netloc == f"{HOST}:{kernoid.port}", f"the endpoint is the instance's: {endpoint.netloc}")
    status, answer = kernoid.request("GET", f"{endpoint.path}/Users", headers={"authorization": f"Bearer {token}"})
    check(status == 200, f"the directory comes in with its token: {status} {answer}")
    both = first["kernoid_account.both"]["id"]
    services = {service["service"] for service in kernoid.admin("GET", f"/v1/accounts/{both}/services", tenant=tenant)["items"]
                if service["state"] == "on"}
    check(services == {"mail", "calendars"}, f"the services of an account: {services}")
    deploy = first["kernoid_service_account.deploy"]["id"]
    token = kernoid.login(run.run("output", "-raw", "service_client_id").stdout, secret, grant_type="client_credentials",
                          scope="openid")
    check(token[0] != 401, f"the service account's secret is right: {token}")
    left = kernoid.admin("GET", f"/v1/service-accounts/{deploy}/secrets", tenant=tenant)["items"]
    check(len(left) == 1, f"the secrets of the runs are gone: {len(left)}")

    step("change everything in place")
    run.env |= {"TF_VAR_changed": "true", "TF_VAR_client_secret": SECRET2, "TF_VAR_webhook_secret": SIGNING2}
    plan = run.plan()
    in_place(plan)
    check(len(plan) == 44, f"44 resources change, not {len(plan)}")
    run.run("apply", "-input=false", "plan")
    run.settled()
    check(app_login(SECRET2) == 200 and app_login(SECRET) == 401, "the application has its new secret, and only that")
    ada = first["kernoid_account.ada"]["id"]
    addresses = kernoid.admin("GET", f"/v1/accounts/{ada}/addresses", tenant=tenant)["items"]
    check({a["address"]: a["primary"] for a in addresses} == {"ada.l@acme.test": True, "countess@acme.test": False},
          f"the account has the new addresses: {addresses}")

    step("changes made elsewhere")
    state = run.state()
    ids = {name: values.get("id") for name, values in state.items()}
    group, project = ids["kernoid_group.editors"], ids["kernoid_project.todo"]
    def elsewhere(method, path, body=None):
        kernoid.admin(method, path, body, tenant)
    elsewhere("PATCH", f"/v1/groups/{group}", {"name": "Renamed"})
    elsewhere("DELETE", f"/v1/groups/{group}/members/{ada}")
    elsewhere("DELETE", f"/v1/applications/{ids['kernoid_application.browser']}")
    elsewhere("PATCH", f"/v1/accounts/{ada}", {"active": False, "display_name": "Someone"})
    elsewhere("DELETE", f"/v1/roles/helpdesk/group/{group}")
    elsewhere("PUT", "/v1/tenant/login-policy", {"usernames": True, "email_login": False, "password_reset": True})
    elsewhere("DELETE", f"/v1/identity-providers/{ids['kernoid_identity_provider.oidc']}/secret")
    secret_id = ids["kernoid_service_account_secret.deploy"]
    elsewhere("DELETE", f"/v1/service-accounts/{deploy}/secrets/{secret_id}")
    elsewhere("PUT", f"/v1/accounts/{ids['kernoid_account.guest']}/username", {"username": "stranger"})
    elsewhere("DELETE", f"/v1/accounts/{ids['kernoid_account.both']}/services/mail")
    info = ids["kernoid_shared_mailbox.info"]
    elsewhere("DELETE", f"/v1/accounts/{info}/mail/access?grantee_kind=group&grantee_id={group}")
    elsewhere("DELETE", f"/v1/webhooks/{ids['kernoid_webhook.staff']}")
    elsewhere("DELETE", f"/v1/limits/mail.sent/{info}")
    elsewhere("DELETE", "/v1/privacy/retention/mail.trash")
    elsewhere("DELETE", f"/v1/privacy/holds/{ids['kernoid_hold.ada']}")
    elsewhere("DELETE", f"/v1/scim-tokens/{ids['kernoid_scim_token.directory']}")
    only(run.plan(), kernoid_account__guest="update", kernoid_account__both="update",
         kernoid_mail_share__editors="create", kernoid_webhook__staff="create", kernoid_limit__info="create",
         kernoid_retention_rule__trash="create", kernoid_hold__ada="create", kernoid_scim_token__directory="create",
         kernoid_group__editors="update", kernoid_group_membership__ada="create",
         kernoid_application__browser="create", kernoid_account__ada="update",
         kernoid_role_assignment__helpdesk="create", kernoid_login_policy__acme="update",
         kernoid_identity_provider__oidc="update", kernoid_service_account_secret__deploy="create")
    run.run("apply", "-input=false", "plan")
    run.settled()
    for name in ("server", "browser"):
        elsewhere("DELETE", f"/v1/applications/{run.state()[f'kernoid_application.{name}']['id']}")
    elsewhere("DELETE", f"/v1/projects/{project}/authorizations/user/group/{group}")
    elsewhere("DELETE", f"/v1/projects/{project}/grants/{kernoid.home}")
    elsewhere("DELETE", f"/v1/projects/{project}")
    plan = run.plan()
    check({name for name, actions in plan.items() if actions == ["create"]} == {
        "kernoid_project.todo", "kernoid_project_role.user", "kernoid_project_authorization.editors",
        "kernoid_project_grant.home", "kernoid_application.server", "kernoid_application.browser"},
        f"what went with the project is planned anew: {plan}")
    run.run("apply", "-input=false", "plan")
    run.settled()

    step("import everything")
    state = run.state()
    copy = make("import", ROOT / "tests" / "acceptance", variables | {"changed": "true", "client_secret": SECRET2,
                                                                         "webhook_secret": SIGNING2})
    (copy.dir / "import.tf").write_text(import_blocks(state))
    plan = copy.plan()
    # What kernoid does not tell cannot be imported: it is set once more.
    untold = {"kernoid_domain_verification.acme": {"trust"}, "kernoid_account.ada": {"password_version"}, "kernoid_application.server": {"client_secret_version"},
              "kernoid_identity_provider.oidc": {"client_secret_version", "issuer"},
              "kernoid_identity_provider.saml": {"saml"}, "kernoid_account.guest": {"email_verified"},
              "kernoid_webhook.staff": {"secret_version"}, "kernoid_instance_webhook.watch": {"secret_version"},
              "kernoid_account.both": {"delete_on_destroy"}, "kernoid_shared_mailbox.info": {"delete_on_destroy"},
              "kernoid_drive.shared": {"delete_content"}}
    for address, actions in plan.items():
        if address.split(".")[0] in SECRETS_ONCE:
            continue
        change = copy.changes[address]
        differ = {name for name in change["after"] if change["before"].get(name) != change["after"][name]}
        check(actions == ["update"] and differ <= untold.get(address, set()), f"{address}: {actions} {differ}")
    copy.run("apply", "-input=false", "plan")
    copy.settled()
    # The first directory still agrees, but for the secret that is only in one state.
    run.settled()
    copy.apply("-destroy", "-target=kernoid_service_account_secret.deploy", "-target=kernoid_scim_token.directory")

    step("destroy everything")
    run.run("destroy", "-input=false", "-auto-approve")
    check("deactivated, not deleted" in run.said, "it says what stays")
    check("The domain stays with the tenant" in run.said, "it says that the domain stays")
    check("The consent text stays" in run.said, "it says that the text of a consent stays")
    check(run.state() == {}, "the state is empty")
    left = {account["address"] for account in kernoid.admin("GET", "/v1/accounts", tenant=tenant)["items"]}
    check(not left & {"both@acme.test", "info@acme.test"}, f"what was to be deleted is gone for good: {left}")
    summary = kernoid.admin("GET", f"/v1/instance/tenants/{tenant}")
    check(summary["active"] is False, "the tenant is deactivated")
    for path in ("groups", "projects", "applications", "identity-providers", "drives"):
        items = kernoid.admin("GET", f"/v1/{path}", tenant=tenant)["items"]
        check(items == [], f"{path} is empty: {items}")
    no_secrets(kernoid, run, copy)


def one_way_to_tenants(kernoid, make, _work):
    step("the login's own tenant, the instance, imports by identity")
    config = f"""
provider "kernoid" {{}}
import {{
  to = kernoid_instance.this
  id = "{kernoid.instance}"
}}
resource "kernoid_instance" "this" {{
  name                = "Ours"
  registration_tenant = "{kernoid.home}"
}}
resource "kernoid_group" "own" {{
  name = "In the own tenant"
}}
data "kernoid_account" "admin" {{
  address = "admin@home.test"
}}
resource "kernoid_group_membership" "admin" {{
  group   = kernoid_group.own.id
  account = data.kernoid_account.admin.id
}}
"""
    run = make("own", config)
    run.plan()
    planned = run.changes["kernoid_group.own"]["after"]["tenant"]
    check(planned == kernoid.home, "the plan shows the tenant of what names none")
    run.apply()
    run.settled()
    check(kernoid.admin("GET", "/v1/instance/details")["name"] == "Ours", "the instance has its new name")
    own = run.state()["kernoid_group.own"]
    other = make("identity", f"""
import {{
  to       = kernoid_group.own
  identity = {{ tenant = "{own['tenant']}", id = "{own['id']}" }}
}}
import {{
  to = kernoid_group.short
  id = "{own['id']}"
}}
resource "kernoid_group" "own" {{
  name = "In the own tenant"
}}
resource "kernoid_group" "short" {{
  name = "In the own tenant"
}}
""")
    other.apply()
    other.settled()
    run.run("destroy", "-input=false", "-auto-approve")
    only(other.plan(), kernoid_group__own="create", kernoid_group__short="create")


def lost_answers(kernoid, make, _work):
    step("answers lost on the way")
    lossy = Lossy(kernoid.port)
    names = {"group": "groups", "project": "projects", "drive": "drives", "service_account": "service-accounts"}
    config = "".join(f'resource "kernoid_{kind}" "x" {{\n  name = "Only one"\n}}\n' for kind in names)
    config += """
ephemeral "kernoid_service_account_secret" "run" {
  service_account = kernoid_service_account.x.id
}
resource "kernoid_application" "x" {
  project               = kernoid_project.x.id
  name                  = "Only one"
  kind                  = "confidential"
  client_secret         = ephemeral.kernoid_service_account_secret.run.client_secret
  client_secret_version = 1
}
"""
    names["application"] = "applications"
    run = make("lossy", config, url=lossy.url)
    run.apply()
    check(lossy.lost >= len(names) + 1, f"answers were lost: {lossy.lost}")
    for path in names.values():
        there = [item for item in kernoid.admin("GET", f"/v1/{path}")["items"] if item["name"] == "Only one"]
        check(len(there) == 1, f"one object in {path}, not {len(there)}")
    account = run.state()["kernoid_service_account.x"]["id"]
    left = kernoid.admin("GET", f"/v1/service-accounts/{account}/secrets")["items"]
    check(left == [], f"no secret is left over: {left}")
    run.settled()
    run.run("destroy", "-input=false", "-auto-approve")
    lossy.server.shutdown()


def for_good(kernoid, make, _work):
    step("deleted for good, where the configuration says so")
    def config(tenant="", held=False):
        hold = 'resource "kernoid_hold" "x" {\n  tenant  = kernoid_tenant.x.id\n  account = kernoid_account.x.id\n  reason  = "A case"\n}\n'
        return f"""
terraform {{
  required_providers {{
    kernoid = {{ source = "kernoid/kernoid" }}
  }}
}}
resource "kernoid_tenant" "x" {{
  name = "For good"
{tenant}}}
resource "kernoid_domain" "x" {{
  tenant = kernoid_tenant.x.id
  domain = "gone.test"
}}
resource "kernoid_domain_verification" "x" {{
  tenant = kernoid_tenant.x.id
  domain = kernoid_domain.x.domain
  trust  = true
}}
resource "kernoid_account" "x" {{
  tenant            = kernoid_tenant.x.id
  address           = "x@${{kernoid_domain_verification.x.domain}}"
  display_name      = "X"
  delete_on_destroy = true
}}
resource "kernoid_service_account" "x" {{
  tenant            = kernoid_tenant.x.id
  name              = "X"
  delete_on_destroy = true
}}
{hold if held else ""}"""
    run = make("good", "")
    def write(*args, **options):
        (run.dir / "main.tf").write_text(config(*args, **options))
    write()
    run.apply()
    run.settled()
    made = run.state()
    tenant, account = made["kernoid_tenant.x"]["id"], made["kernoid_account.x"]["id"]
    hold = kernoid.admin("POST", "/v1/privacy/holds", {"account": account, "reason": "Made elsewhere"}, tenant)["id"]
    only_account = ("destroy", "-input=false", "-auto-approve", "-target=kernoid_account.x")
    run.fails("hold", command=only_account)
    check("kernoid_account.x" in run.state(), "what was not deleted stays in the state")
    kernoid.admin("DELETE", f"/v1/privacy/holds/{hold}", tenant=tenant)
    run.run(*only_account)
    left = kernoid.admin("GET", "/v1/accounts", tenant=tenant)["items"]
    check(account not in {one["id"] for one in left}, f"the account is gone: {left}")
    run.apply()
    check(run.state()["kernoid_account.x"]["id"] != account, "its address is free again")
    # A tenant that is still used goes only if the configuration says that too.
    stays = kernoid.admin("POST", "/v1/projects", {"name": "Made elsewhere"}, tenant)
    write("  delete_on_destroy = true\n")
    run.apply()
    run.settled()
    run.fails("still has", command=("destroy", "-input=false", "-auto-approve"))
    check(set(run.state()) == {"kernoid_tenant.x"}, f"only the tenant is left: {set(run.state())}")
    check(stays["id"] in {one["id"] for one in kernoid.admin("GET", "/v1/projects", tenant=tenant)["items"]},
          "a refused deletion takes nothing")
    write("  delete_on_destroy = true\n  delete_content    = true\n")
    run.apply("-target=kernoid_tenant.x")
    run.run("destroy", "-input=false", "-auto-approve")
    check(run.state() == {}, "the state is empty")
    status, answer = kernoid.request("GET", f"/v1/instance/tenants/{tenant}", headers={"authorization": f"Bearer {kernoid.token}"})
    check(status == 404, f"the tenant is gone: {status} {answer}")


def refusals(kernoid, make, _work):
    step("refusals say where")
    group = 'resource "kernoid_group" "x" {\n  name = "Group"\n%s}\n'
    run = make("unverified", 'resource "kernoid_account" "x" {\n  address      = "x@nowhere.test"\n  display_name = "X"\n}\n')
    run.fails("kernoid refused it", "address = \"x@nowhere.test\"")
    make("address", group % '  addresses = ["x@nowhere.test"]\n').fails("addresses = [\"x@nowhere.test\"]")
    make("case", group % '  addresses = ["X@home.test"]\n').fails("lower case", command=("validate",))
    make("taken", 'resource "kernoid_account" "x" {\n  address      = "admin@home.test"\n  display_name = "X"\n}\n').fails(
        "in use elsewhere", "import it", "address = \"admin@home.test\"")
    make("role", 'resource "kernoid_role" "x" {\n  name        = "x"\n  permissions = ["fly"]\n}\n').fails(
        "permissions = [\"fly\"]")
    make("tenant", group % '  tenant = "01a00000-0000-7000-8000-000000000000"\n').fails("The tenant does not exist")
    make("secretless", """
resource "kernoid_project" "x" {
  name = "X"
}
resource "kernoid_application" "x" {
  project = kernoid_project.x.id
  name    = "X"
  kind    = "confidential"
}
""").fails("Missing secret", command=("plan",))
    make("instance", 'resource "kernoid_instance" "x" {\n  name = "X"\n}\n').fails("Import it", kernoid.instance)
    late = make("late", """
resource "kernoid_domain" "x" {
  domain = "unseen.test"
}
resource "kernoid_domain_verification" "x" {
  domain  = kernoid_domain.x.domain
  timeout = 1
}
""")
    late.fails("The domain is not verified", "Not within 1 seconds", "domain = kernoid_domain.x.domain")
    only(late.plan(), kernoid_domain_verification__x="create")
    late.run("destroy", "-input=false", "-auto-approve")
    wrong = make("login", group % "")
    wrong.env["KERNOID_CLIENT_SECRET"] = kernoid.secret[:-4] + "AAAA"
    wrong.fails("The login was not accepted")
    nowhere = make("nowhere", group % "", url=f"http://{HOST}:{free_port()}")
    nowhere.fails("kernoid cannot be reached")


def pages(_kernoid, make, _work):
    step("the examples of the pages")
    make("pages", ROOT / "examples" / "pages").run("validate")


def example(kernoid, make, _work):
    step("the example")
    run = make("example", ROOT / "examples" / "todo", {
        "domain": "todo.test", "administrator": "grace@todo.test", "client_secret": SECRET, "password": PASSWORD,
        "trust_domain": "true"})
    run.apply()
    run.settled()
    run.fails("The tenant's last administrator", "active = false", command=(
        "destroy", "-input=false", "-auto-approve", "-target=kernoid_role_assignment.administrator"))
    run.env["TF_VAR_active"] = "false"
    run.apply()
    run.settled()
    run.run("destroy", "-input=false", "-auto-approve")
    check("The role assignment stays" in run.said, "it says that the administrator stays")
    no_secrets(kernoid, run)


def installation(kernoid, make, _work):
    step("a whole small installation")
    run = make("installation", ROOT / "examples" / "installation", {
        "domain": "small.test", "client_secret": SECRET, "webhook_secret": SIGNING, "password": PASSWORD, "trust_domain": "true",
        "people": json.dumps({"grace": {"name": "Grace", "administrator": True}, "alan": {"name": "Alan"}})})
    run.apply()
    run.settled()
    state = run.state()
    tenant = state["kernoid_tenant.this"]["id"]
    alan = state['kernoid_account.people["alan"]']["id"]
    services = {service["service"] for service in kernoid.admin("GET", f"/v1/accounts/{alan}/services", tenant=tenant)["items"]
                if service["state"] == "on"}
    check(services == {"mail", "calendars", "files"}, f"what the rules give: {services}")
    run.env["TF_VAR_active"] = "false"
    run.apply()
    run.settled()
    run.run("destroy", "-input=false", "-auto-approve")
    check(run.state() == {}, "the state is empty")
    no_secrets(kernoid, run)


if __name__ == "__main__":
    main()
