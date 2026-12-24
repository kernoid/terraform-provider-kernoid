// SPDX-License-Identifier: MIT
//! The administration API: logging in, sending a request until it is answered, and what a refusal means.
//!
//! Every request can be repeated. A `POST` carries an idempotency key that stays the same over all its attempts, so that
//! an answer lost on the way does not make a second object; the others are repeatable by themselves.

use std::{fmt, net::Ipv4Addr, time::Duration};

use kernoid_http::{Kind, Method, Url};
use kernoid_tofu::{Cancel, Context, Diagnostic, Error, Object, Path, Value};
use serde_json::{Value as Json, json};
use tokio::{
    sync::{Mutex, OnceCell},
    time::{Instant, sleep},
};

/// What a service account asks for to administer (KPR 0024, 4).
const SCOPE: &str = "urn:kernoid:admin";
/// The most of an answer that is read.
const MAX_ANSWER: usize = 16 << 20;
const ATTEMPTS: u32 = 6;
/// The longest the server may tell a request to wait.
const MAX_PAUSE: Duration = Duration::from_secs(60);
/// A token is renewed this long before it ends.
const MARGIN: Duration = Duration::from_secs(60);

/// How the provider logs in.
pub enum Login {
    /// A token made elsewhere. It cannot be renewed.
    Token(String),
    /// A service account, which gets its tokens itself.
    Service { id: String, secret: String },
}

/// The connection to an instance of kernoid.
pub struct Client {
    http: kernoid_http::Client,
    url: Url,
    login: Login,
    token: Mutex<Option<(String, Instant)>>,
    /// The tenant of resources that name none; else the login's own.
    tenant: Option<String>,
    own: OnceCell<String>,
    /// The first pause between two attempts; it doubles.
    pause: Duration,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client").field("url", &self.url.as_str()).finish_non_exhaustive()
    }
}

/// Why a request did not work. Its text has what the server said, which never quotes a secret.
#[derive(Debug, Clone)]
pub struct Failure {
    /// The answer's status; none without an answer.
    pub status: Option<u16>,
    pub detail: String,
    /// The server's own word on when to try again.
    after: Option<Duration>,
    /// Whether the same request may work in a moment.
    passes: bool,
    /// The member of the body, or the parameter, that is at fault, if the server names one.
    member: Option<String>,
}

impl Failure {
    /// What the provider itself has to say, with the status that comes closest.
    pub fn new(status: u16, detail: impl Into<String>) -> Self {
        Failure { status: Some(status), detail: detail.into(), after: None, passes: false, member: None }
    }

    fn without_answer(error: &kernoid_http::Error) -> Self {
        let passes = matches!(error.kind(), Kind::Connect | Kind::Timeout | Kind::Io | Kind::Protocol);
        Failure { status: None, detail: error.to_string(), after: None, passes, member: None }
    }

    fn of(status: u16, body: &[u8], after: Option<Duration>) -> Self {
        let body: Json = serde_json::from_slice(body).unwrap_or_default();
        // Problem details (RFC 9457), or an OAuth error (RFC 6749, 5.2).
        let said = ["detail", "error_description", "title", "error"].into_iter().find_map(|name| body[name].as_str());
        let detail = said.map_or_else(|| format!("The server answered with status {status}."), str::to_owned);
        let passes =
            matches!(status, 429 | 502 | 503 | 504) || status == 409 && detail.contains("still being worked on");
        // Where it is: a JSON Pointer into the body, `#/members/3`, or the name of a parameter (kernoid's KPR 0024, 4).
        let place = &body["errors"][0];
        let pointer = place["pointer"].as_str().and_then(|pointer| pointer.strip_prefix("#/"));
        let member = pointer.and_then(|pointer| pointer.split('/').next()).or_else(|| place["parameter"].as_str());
        Failure { status: Some(status), detail, after, passes, member: member.map(str::to_owned) }
    }

    /// The object asked for is not there – and not just a service that is switched off, or an address that is not
    /// kernoid's.
    pub fn is_gone(&self) -> bool {
        self.status == Some(404) && self.detail.ends_with("does not exist")
    }

    /// Nothing, if the object to change is gone: whoever removes it has what they want.
    pub fn unless_gone(self) -> Answer<()> {
        if self.is_gone() { Ok(()) } else { Err(self) }
    }

    pub fn is_conflict(&self) -> bool {
        self.status == Some(409)
    }

    fn summary(&self) -> &'static str {
        match self.status {
            None => "kernoid cannot be reached",
            Some(401) => "The login was not accepted",
            Some(403) => "Not allowed",
            Some(404) => "Not found",
            Some(409) => "It exists already",
            Some(400 | 413 | 422) => "kernoid refused it",
            Some(_) => "kernoid failed",
        }
    }

    /// Whether what the configuration says is the reason.
    fn is_about_values(&self) -> bool {
        matches!(self.status, Some(400 | 404 | 409 | 413 | 422))
    }

    /// The error at `attribute`, if a value is the reason.
    pub fn at(self, attribute: &str) -> Error {
        self.among(&[("", attribute)])
    }

    /// The error at the attribute the server names – as its member of the body is called, or a name for it in `words` –,
    /// else at the first one whose word is in the server's text: a refusal for how things are names none.
    pub fn among(self, words: &[(&str, &str)]) -> Error {
        let text = self.detail.to_lowercase();
        let member = self.member.as_deref();
        let same = words.iter().find(|(_, attribute)| member == Some(attribute));
        let called = || words.iter().find(|(word, _)| member.is_some_and(|member| *word == member));
        let told = || words.iter().find(|(word, _)| text.contains(word));
        let named = same.or_else(called).or_else(told).filter(|_| self.is_about_values());
        let diagnostic = Diagnostic::error(self.summary(), sentence(&self.detail));
        match named {
            Some((_, attribute)) => diagnostic.at(Path::attribute(*attribute)).into(),
            None => diagnostic.into(),
        }
    }

    /// The error at the attribute whose value the server quotes, else by [words](Self::among).
    pub fn about(self, attributes: &Object, names: &[&str], words: &[(&str, &str)]) -> Error {
        let quotes = |text: &str| !text.is_empty() && self.detail.contains(&format!("{text:?}"));
        let holds = |value: &Value| match value {
            Value::String(text) => quotes(text),
            Value::List(elements) => {
                elements.iter().any(|element| matches!(element, Value::String(text) if quotes(text)))
            }
            _ => false,
        };
        match names.iter().find(|name| holds(attributes.value(name))) {
            Some(name) => self.at(name),
            None => match names.iter().find(|name| self.member.as_deref() == Some(name)) {
                Some(name) => self.at(name),
                None => self.among(words),
            },
        }
    }
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        failure.among(&[])
    }
}

/// kernoid's details start in lower case and end without a full stop.
fn sentence(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().map(|first| first.to_uppercase().to_string()).unwrap_or_default();
    let end = if text.ends_with(['.', '!', '?']) { "" } else { "." };
    format!("{first}{}{end}", chars.as_str())
}

pub type Answer<T> = Result<T, Failure>;

impl Client {
    pub fn new(url: Url, login: Login, tenant: Option<String>) -> Result<Self, kernoid_http::Error> {
        let mut http = kernoid_http::Client::builder()
            .user_agent(concat!("terraform-provider-kernoid/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(60));
        // Not every system's resolver knows that these names are this computer (RFC 6761, 6.3).
        if let Some(host) = url.host_str().filter(|host| host.ends_with(".localhost")) {
            http = http.resolve(host, Ipv4Addr::LOCALHOST.into());
        }
        let (token, own, pause) = (Mutex::default(), OnceCell::new(), Duration::from_millis(500));
        Ok(Self { http: http.build()?, url, login, token, tenant, own, pause })
    }

    /// The token to send. One at a time asks for a new one; the others wait for it.
    async fn token(&self, refused: Option<&str>) -> Answer<String> {
        let (id, secret) = match &self.login {
            Login::Token(token) => return Ok(token.clone()),
            Login::Service { id, secret } => (id, secret),
        };
        let mut kept = self.token.lock().await;
        if let Some((token, until)) = &*kept
            && *until > Instant::now()
            && refused != Some(token)
        {
            return Ok(token.clone());
        }
        let form = [("grant_type", "client_credentials"), ("scope", SCOPE)];
        let request = self.http.post(self.path(&["oauth", "v2", "token"])?).basic_auth(id, secret).form(&form);
        let answer = read(request).await.map_err(|failure| match failure.status {
            Some(400 | 401) => {
                let detail = format!("The service account cannot log in: {}", failure.detail);
                Failure { status: Some(401), detail, ..failure }
            }
            _ => failure,
        })?;
        let Some(token) = answer["access_token"].as_str() else {
            return Err(Failure::new(500, "The server's answer to the login has no token."));
        };
        let life = Duration::from_secs(answer["expires_in"].as_u64().unwrap_or(0));
        *kept = Some((token.to_owned(), Instant::now() + life.saturating_sub(MARGIN)));
        Ok(token.to_owned())
    }

    /// The issuer as the discovery document has it (OpenID Connect Discovery 1.0, 4).
    pub async fn issuer(&self) -> Answer<String> {
        let document = read(self.http.get(self.path(&[".well-known", "openid-configuration"])?)).await?;
        let issuer = document["issuer"].as_str().map(str::to_owned);
        issuer.ok_or_else(|| Failure::new(500, "The discovery document has no issuer."))
    }

    /// The address of a resource; each segment is one, whatever is in it.
    fn path(&self, segments: &[&str]) -> Answer<Url> {
        if let Some(wrong) = segments.iter().find(|segment| matches!(**segment, "" | "." | "..")) {
            return Err(Failure::new(400, format!("\"{wrong}\" names nothing")));
        }
        let mut url = self.url.clone();
        url.path_segments_mut()
            .map_err(|()| Failure::new(400, "the address of the instance cannot have a path"))?
            .pop_if_empty()
            .extend(segments);
        Ok(url)
    }
}

/// Sends a request once.
async fn read(request: kernoid_http::RequestBuilder) -> Answer<Json> {
    let lost = |error: kernoid_http::Error| Failure::without_answer(&error);
    let answer = request.header("accept", "application/json").send().await.map_err(lost)?;
    let status = answer.status();
    let after = answer.headers().get("retry-after").and_then(|after| after.parse().ok()).map(Duration::from_secs);
    let body = answer.bytes(MAX_ANSWER).await.map_err(lost)?;
    if !status.is_success() {
        return Err(Failure::of(status.as_u16(), &body, after));
    }
    if body.is_empty() {
        return Ok(Json::Null);
    }
    serde_json::from_slice(&body)
        .map_err(|_| Failure::new(500, "The answer is not from kernoid's administration API. Is the address right?"))
}

/// The administration API for one tenant, or for the instance.
#[derive(Clone)]
pub struct Api<'a> {
    client: &'a Client,
    pub tenant: Option<String>,
    cancel: Option<Cancel>,
}

impl fmt::Debug for Api<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Api").field("tenant", &self.tenant).finish_non_exhaustive()
    }
}

/// The API for the instance as a whole.
pub fn instance(cx: &Context<Client>) -> Result<Api<'_>, Error> {
    Ok(Api { client: cx.client()?, tenant: None, cancel: Some(cx.cancel.clone()) })
}

/// The API for the tenant an object names in its attribute `tenant`, else the provider's, else the login's own.
pub async fn tenant<'a>(cx: &'a Context<Client>, object: &Object) -> Result<Api<'a>, Error> {
    let mut api = instance(cx)?;
    let tenant = match object.get::<Option<String>>("tenant")? {
        Some(tenant) => tenant,
        None => api.default_tenant().await?,
    };
    api.tenant = Some(tenant);
    Ok(api)
}

impl Api<'_> {
    #[cfg(test)]
    pub fn of<'a>(client: &'a Client, tenant: Option<&str>) -> Api<'a> {
        Api { client, tenant: tenant.map(str::to_owned), cancel: None }
    }

    /// The tenant of an object that names none.
    pub async fn default_tenant(&self) -> Answer<String> {
        match &self.client.tenant {
            Some(tenant) => Ok(tenant.clone()),
            None => self.own_tenant().await,
        }
    }

    /// The tenant the login belongs to; it is asked for once.
    pub async fn own_tenant(&self) -> Answer<String> {
        let own = Api { tenant: None, ..self.clone() };
        let ask = || async {
            let tenant = own.get(&["tenant"]).await?;
            let id = tenant.as_ref().and_then(|tenant| tenant["id"].as_str());
            id.map(str::to_owned).ok_or_else(|| Failure::new(500, "The login belongs to no tenant."))
        };
        self.client.own.get_or_try_init(ask).await.cloned()
    }

    /// Waits; false if the person has cancelled the run.
    pub async fn wait(&self, time: Duration) -> bool {
        match &self.cancel {
            Some(cancel) => tokio::select! {
                () = sleep(time) => !cancel.is_cancelled(),
                () = cancel.cancelled() => false,
            },
            None => {
                sleep(time).await;
                true
            }
        }
    }

    /// Sends a request until it is answered for good. `path` follows `/v1`.
    async fn send(&self, method: Method, path: &[&str], query: &[(&str, &str)], body: Option<&Json>) -> Answer<Json> {
        let mut url = self.client.path(&[&["v1"], path].concat())?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let key = if method == Method::POST {
            let key = kernoid_crypt::secret::token();
            Some(key.map_err(|error| Failure::new(500, error.to_string()))?)
        } else {
            None
        };
        let (mut attempt, mut pause, mut refused) = (1, self.client.pause, None::<String>);
        loop {
            let answer = async {
                let token = self.client.token(refused.as_deref()).await?;
                let mut request = self.client.http.request(method.clone(), &url).bearer_auth(&token);
                if let Some(tenant) = &self.tenant {
                    request = request.header("kernoid-tenant", tenant);
                }
                if let Some(key) = &key {
                    request = request.header("idempotency-key", key);
                }
                if let Some(body) = body {
                    request = request.json(body);
                }
                match read(request).await {
                    // The token may have been withdrawn, or the clocks differ: once with a new one.
                    Err(failure) if failure.status == Some(401) && refused.is_none() => {
                        refused = Some(token);
                        Err(Failure { after: Some(Duration::ZERO), ..failure })
                    }
                    answer => answer,
                }
            }
            .await;
            let Err(failure) = answer else { return answer };
            let renew = failure.after == Some(Duration::ZERO) && failure.status == Some(401);
            let renew = renew && matches!(self.client.login, Login::Service { .. });
            if attempt == ATTEMPTS || !(renew || failure.passes) {
                return Err(failure);
            }
            attempt += 1;
            let wait = if renew { Duration::ZERO } else { failure.after.unwrap_or(pause) };
            if wait > MAX_PAUSE || !self.wait(wait).await {
                return Err(failure);
            }
            pause *= 2;
        }
    }

    /// The object at `path`; none if it does not exist.
    pub async fn get(&self, path: &[&str]) -> Answer<Option<Json>> {
        match self.send(Method::GET, path, &[], None).await {
            Ok(object) => Ok(Some(object)),
            Err(failure) if failure.is_gone() => Ok(None),
            Err(failure) => Err(failure),
        }
    }

    pub async fn post(&self, path: &[&str], body: &Json) -> Answer<Json> {
        self.send(Method::POST, path, &[], Some(body)).await
    }

    pub async fn put(&self, path: &[&str], body: Option<&Json>) -> Answer<Json> {
        self.send(Method::PUT, path, &[], body).await
    }

    /// Changes the members that are in `body`; nothing is sent for none.
    pub async fn patch(&self, path: &[&str], body: Json) -> Answer<()> {
        if body.as_object().is_none_or(serde_json::Map::is_empty) {
            return Ok(());
        }
        self.send(Method::PATCH, path, &[], Some(&body)).await.map(drop)
    }

    /// Removes the object at `path`; that it is gone already is fine.
    pub async fn delete(&self, path: &[&str], query: &[(&str, &str)]) -> Answer<()> {
        match self.send(Method::DELETE, path, query, None).await {
            Err(failure) if !failure.is_gone() => Err(failure),
            _ => Ok(()),
        }
    }

    /// The first element of a list `wanted` accepts, all pages through; none if the list's own object is gone.
    pub async fn find(&self, path: &[&str], wanted: impl Fn(&Json) -> bool) -> Answer<Option<Json>> {
        let mut found = None;
        self.walk(path, |item| {
            let hit = wanted(&item);
            if hit {
                found = Some(item);
            }
            !hit
        })
        .await?;
        Ok(found)
    }

    /// All elements of a list `wanted` accepts.
    pub async fn all(&self, path: &[&str], wanted: impl Fn(&Json) -> bool) -> Answer<Vec<Json>> {
        let mut found = Vec::new();
        self.walk(path, |item| {
            if wanted(&item) {
                found.push(item);
            }
            true
        })
        .await?;
        Ok(found)
    }

    /// Hands every element of a list to `each`, until that says to stop.
    async fn walk(&self, path: &[&str], mut each: impl FnMut(Json) -> bool) -> Answer<()> {
        let mut cursor = None::<String>;
        loop {
            let mut query = vec![("limit", "500")];
            query.extend(cursor.as_deref().map(|cursor| ("cursor", cursor)));
            let mut page = match self.send(Method::GET, path, &query, None).await {
                Err(failure) if failure.is_gone() => return Ok(()),
                page => page?,
            };
            let Json::Array(items) = page["items"].take() else { return Ok(()) };
            for item in items {
                if !each(item) {
                    return Ok(());
                }
            }
            match page["next"].take() {
                Json::String(next) if cursor.as_ref() != Some(&next) => cursor = Some(next),
                _ => return Ok(()),
            }
        }
    }

    /// An answer's id; every object that is created has one.
    pub fn id(answer: &Json) -> Answer<String> {
        answer["id"].as_str().map(str::to_owned).ok_or_else(|| Failure::new(500, "The server's answer has no id."))
    }
}

/// A body of one member.
pub fn member(name: &str, value: impl Into<Json>) -> Json {
    json!({ name: value.into() })
}

#[cfg(test)]
mod tests;
