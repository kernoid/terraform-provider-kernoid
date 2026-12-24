// SPDX-License-Identifier: MIT
use std::sync::{Arc, Mutex as StdMutex};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

use super::*;

/// A request as the server got it: its first line, its headers in lower case, its body.
#[derive(Debug, Clone)]
struct Got {
    line: String,
    head: String,
    body: String,
}

impl Got {
    fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().find_map(|line| line.strip_prefix(name)?.strip_prefix(": "))
    }
}

/// What the server answers: a status with a body and headers, or nothing at all.
type Said = Option<(u16, String, &'static str)>;

fn ok(body: Json) -> Said {
    Some((200, body.to_string(), ""))
}

fn problem(status: u16, detail: &str) -> Said {
    Some((status, json!({ "title": "x", "detail": detail }).to_string(), ""))
}

/// A server that answers logins with `token-1`, `token-2`, … and everything else with `answers`, one after the other.
async fn server(login: Login, answers: Vec<Said>) -> (Client, Arc<StdMutex<Vec<Got>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
    let got = Arc::new(StdMutex::new(Vec::new()));
    let seen = got.clone();
    tokio::spawn(async move {
        let (mut answers, mut logins) = (answers.into_iter(), 0);
        loop {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut bytes = Vec::new();
            let request = loop {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                if let Some((head, body)) = text.split_once("\r\n\r\n") {
                    let (line, head) = head.split_once("\r\n").unwrap();
                    let request = Got { line: line.into(), head: lower_names(head), body: body.into() };
                    let length = request.header("content-length").map_or(0, |length| length.parse().unwrap());
                    if body.len() >= length {
                        break request;
                    }
                }
                assert!(stream.read_buf(&mut bytes).await.unwrap() > 0, "a whole request");
            };
            let answer = if request.line.starts_with("POST /oauth/v2/token ") {
                logins += 1;
                ok(json!({ "access_token": format!("token-{logins}"), "expires_in": 900 }))
            } else {
                answers.next().expect("no more requests than answers")
            };
            seen.lock().unwrap().push(request);
            if let Some((status, body, headers)) = answer {
                let length = body.len();
                let answer = format!(
                    "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {length}\r\n{headers}\
                     connection: close\r\n\r\n{body}"
                );
                stream.write_all(answer.as_bytes()).await.unwrap();
            }
        }
    });
    let mut client = Client::new(url, login, None).unwrap();
    client.pause = Duration::from_millis(1);
    (client, got)
}

fn lower_names(head: &str) -> String {
    let lines = head.lines().filter_map(|line| line.split_once(": "));
    lines.map(|(name, value)| format!("{}: {value}\n", name.to_lowercase())).collect()
}

fn account() -> Login {
    Login::Service { id: "id".into(), secret: "kss1.hidden".into() }
}

#[tokio::test]
async fn one_login_serves_many_requests() {
    let (client, got) = server(account(), vec![ok(json!({ "id": 1 })), ok(json!({ "id": 2 }))]).await;
    let api = Api::of(&client, Some("t1"));
    let (one, two) = tokio::join!(api.get(&["groups", "a/b ü"]), api.get(&["groups"]));
    assert!(one.unwrap().is_some() && two.unwrap().is_some());
    let got = got.lock().unwrap();
    assert_eq!(got.len(), 3, "one login: {got:?}");
    assert_eq!(got[0].header("authorization"), Some("Basic aWQ6a3NzMS5oaWRkZW4="));
    assert!(got[0].body.contains("scope=urn%3Akernoid%3Aadmin"), "{got:?}");
    assert!(got[1..].iter().any(|got| got.line.starts_with("GET /v1/groups/a%2Fb%20%C3%BC ")), "{got:?}");
    for got in &got[1..] {
        assert_eq!(got.header("authorization"), Some("Bearer token-1"));
        assert_eq!(got.header("kernoid-tenant"), Some("t1"));
        assert_eq!(got.header("idempotency-key"), None);
    }
}

#[tokio::test]
async fn a_repeated_post_keeps_its_key() {
    let busy = "a request with this idempotency key, still being worked on, exists already";
    let answers = vec![None, problem(503, "busy"), problem(409, busy), ok(json!({ "id": "x" })), ok(json!({}))];
    let (client, got) = server(account(), answers).await;
    let api = Api::of(&client, None);
    api.post(&["groups"], &json!({ "name": "a" })).await.unwrap();
    api.post(&["groups"], &json!({ "name": "a" })).await.unwrap();
    let got = got.lock().unwrap();
    let keys: Vec<_> = got[1..].iter().map(|got| got.header("idempotency-key").unwrap()).collect();
    assert_eq!(keys.len(), 5);
    assert!(keys[..4].iter().all(|key| *key == keys[0]), "{keys:?}");
    assert_ne!(keys[4], keys[0], "another request has another key");
}

#[tokio::test]
async fn a_refused_token_is_renewed_once() {
    let (client, got) = server(account(), vec![problem(401, "expired"), ok(json!({}))]).await;
    Api::of(&client, None).get(&["tenant"]).await.unwrap();
    assert_eq!(got.lock().unwrap().last().unwrap().header("authorization"), Some("Bearer token-2"));

    let (client, _) = server(account(), vec![problem(401, "no"), problem(401, "still no")]).await;
    assert_eq!(Api::of(&client, None).get(&["tenant"]).await.unwrap_err().status, Some(401));

    // A token from elsewhere cannot be renewed.
    let (client, got) = server(Login::Token("given".into()), vec![problem(401, "no")]).await;
    assert_eq!(Api::of(&client, None).get(&["tenant"]).await.unwrap_err().status, Some(401));
    assert_eq!(got.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn what_is_not_repeated() {
    let slow = Some((429, String::new(), "retry-after: 3600\r\n"));
    let (client, got) = server(account(), vec![problem(400, "no"), slow]).await;
    let api = Api::of(&client, None);
    assert_eq!(api.put(&["groups", "x"], None).await.unwrap_err().detail, "no");
    assert_eq!(api.get(&["groups"]).await.unwrap_err().status, Some(429));
    assert_eq!(got.lock().unwrap().len(), 3);
    // An empty segment would name another resource.
    assert!(api.delete(&["groups", ""], &[]).await.is_err() && api.get(&["groups", ".."]).await.is_err());
    // Nothing to change is no request.
    api.patch(&["groups", "x"], json!({})).await.unwrap();
    assert_eq!(got.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn gone_is_not_switched_off() {
    let answers = vec![
        problem(404, "the group does not exist"),
        problem(404, "the service files is not available here"),
        problem(404, "the group does not exist"),
        Some((404, "<html>".into(), "")),
    ];
    let (client, _) = server(account(), answers).await;
    let api = Api::of(&client, None);
    assert!(api.get(&["groups", "x"]).await.unwrap().is_none());
    assert!(api.get(&["drives", "x"]).await.is_err(), "it may be there");
    api.delete(&["groups", "x"], &[]).await.unwrap();
    assert!(api.delete(&["groups", "x"], &[]).await.is_err(), "some other server answers");
}

#[tokio::test]
async fn all_pages_of_a_list() {
    let page = |items: &[u8], next: Option<&str>| ok(json!({ "items": items, "next": next }));
    let answers = vec![page(&[1, 2], Some("c+1")), page(&[], Some("c2")), page(&[3], None), page(&[1, 2], Some("c"))];
    let (client, got) = server(account(), answers).await;
    let api = Api::of(&client, None);
    assert_eq!(api.all(&["groups"], |item| *item != 2).await.unwrap(), [json!(1), json!(3)]);
    assert_eq!(api.find(&["groups"], |item| *item == 2).await.unwrap(), Some(json!(2)));
    let got = got.lock().unwrap();
    assert!(got[2].line.starts_with("GET /v1/groups?limit=500&cursor=c%2B1 "), "{got:?}");
    assert_eq!(got.len(), 5, "no page after the one that has it");
}

#[test]
fn where_a_refusal_belongs() {
    let at = |error: Error| error.diagnostics[0].path.clone();
    let failure = |status, detail: &str| Failure::new(status, detail);
    let words = [("project", "project"), ("", "name")];
    assert_eq!(at(failure(400, "the Project is odd").among(&words)), Some(Path::attribute("project")));
    assert_eq!(at(failure(409, "it is there").among(&words)), Some(Path::attribute("name")));
    // The value is not the reason.
    assert_eq!(at(failure(403, "no").among(&words)), None);
    assert_eq!(at(failure(503, "no").among(&words)), None);
    let object = Object::new().with("name", "a").with("uris", vec!["b", "c"]);
    let about = |detail: &str| at(failure(400, detail).about(&object, &["name", "uris"], &[]));
    assert_eq!(about("\"c\" is no address"), Some(Path::attribute("uris")));
    assert_eq!(about("\"d\" is no address"), None);
    // The member kernoid names itself comes before any word of the text.
    let named = |member: &str| Failure { member: Some(member.to_owned()), ..failure(400, "the Project is odd") };
    let words = [("project", "project"), ("signing", "sign_requests"), ("", "name")];
    assert_eq!(at(named("name").among(&words)), Some(Path::attribute("name")));
    assert_eq!(at(named("sign_requests").among(&words)), Some(Path::attribute("sign_requests")));
    assert_eq!(at(named("signing").among(&words)), Some(Path::attribute("sign_requests")));
    assert_eq!(at(named("other").among(&words)), Some(Path::attribute("project")));
}
