use crate::accounts::Token;
use crate::sync::{Change, Pull};
use crate::{App, Server, db, mail, router};
use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use serde_json::{Value, json};
use std::sync::Arc;
use tower::ServiceExt;

const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn plans(on: bool, api: &str) -> crate::plans::Plans { crate::plans::Plans { on, key: Some("sk_test_x".into()), hook: Some("whsec_x".into()), api: api.into(), http: reqwest::Client::new() } }
fn paying(api: &str) -> App { let mut s = Arc::try_unwrap(server()).ok().unwrap(); s.plans = plans(true, api); Arc::new(s) }
fn server() -> App { Arc::new(Server { db: db::Db::open(":memory:").unwrap(), limits: Default::default(), rooms: Default::default(), plans: plans(false, ""), mail: mail::Mail::Kept(Default::default()), hashing: tokio::sync::Semaphore::new(3) }) }
async fn call(app: &App, method: &str, path: &str, token: &str, body: Value) -> (StatusCode, Value) {
    let q = Request::builder().method(method).uri(path).header("content-type", "application/json").header("authorization", format!("Bearer {token}")).body(Body::from(body.to_string())).unwrap();
    let r = router(app.clone()).oneshot(q).await.unwrap();
    let s = r.status();
    (s, serde_json::from_slice(&to_bytes(r.into_body(), 9 << 20).await.unwrap()).unwrap_or(Value::Null))
}
async fn mailed(app: &App) -> String {
    for _ in 0..200 {
        if let mail::Mail::Kept(all) = &app.mail && let Some(m) = all.lock().unwrap().pop() { return m.1 }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    panic!("no email has arrived")
}
fn token(v: Value) -> String { serde_json::from_value::<Token>(v).unwrap().token }
async fn join(app: &App, email: &str) -> String {
    assert_eq!(call(app, "POST", "/v1/register", "", json!({ "email": email, "auth": A })).await.0, StatusCode::NO_CONTENT);
    let code = mailed(app).await;
    token(call(app, "POST", "/v1/confirm", "", json!({ "email": email, "code": code, "device": "PC" })).await.1)
}
fn change(key: &str, updated: i64, body: &str) -> Change { Change { kind: "library".into(), key: key.into(), updated, deleted: false, body: body.into() } }
async fn sync(app: &App, t: &str, cursor: i64, changes: &[Change]) -> Pull {
    let (s, v) = call(app, "POST", "/v1/sync", t, json!({ "cursor": cursor, "changes": changes })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    serde_json::from_value(v).unwrap()
}

#[tokio::test]
async fn account_from_start_to_end() {
    let app = server();
    let t = join(&app, " Ana@Correo.es ").await;
    // The same email again: it answers the same, but only notifies its owner.
    assert_eq!(call(&app, "POST", "/v1/register", "", json!({ "email": "ana@correo.es", "auth": B })).await.0, StatusCode::NO_CONTENT);
    assert_eq!(mailed(&app).await, "existe");
    assert_eq!(call(&app, "POST", "/v1/login", "", json!({ "email": "ana@correo.es", "auth": B })).await, (StatusCode::FORBIDDEN, json!({ "error": "credenciales" })));
    assert_eq!(call(&app, "POST", "/v1/login", "", json!({ "email": "nadie@correo.es", "auth": A })).await.0, StatusCode::FORBIDDEN);
    let t2 = token(call(&app, "POST", "/v1/login", "", json!({ "email": "ana@correo.es", "auth": A })).await.1);

    let secret = Change { kind: "secret".into(), ..change("torbox", 5, "cifrado") };
    sync(&app, &t, 0, &[change("m/1", 5, "x"), secret]).await;
    // Changing the password signs the others out and removes what was encrypted with the old one.
    assert_eq!(call(&app, "POST", "/v1/password", &t2, json!({ "auth": B, "new": B })).await.0, StatusCode::FORBIDDEN);
    assert_eq!(call(&app, "POST", "/v1/password", &t2, json!({ "auth": A, "new": B })).await.0, StatusCode::NO_CONTENT);
    assert_eq!(call(&app, "POST", "/v1/sync", &t, json!({ "cursor": 0 })).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(sync(&app, &t2, 0, &[]).await.changes, [change("m/1", 5, "x")]);

    // Recovery: a wrong code is no good, the right one works only once.
    call(&app, "POST", "/v1/forgot", "", json!({ "email": "ana@correo.es" })).await;
    let code = mailed(&app).await;
    let bad = if code == "000000" { "000001" } else { "000000" };
    let reset = |code: &str| json!({ "email": "ana@correo.es", "auth": A, "code": code });
    assert_eq!(call(&app, "POST", "/v1/reset", "", reset(bad)).await.0, StatusCode::BAD_REQUEST);
    let t3 = token(call(&app, "POST", "/v1/reset", "", reset(&code)).await.1);
    assert_eq!(call(&app, "POST", "/v1/reset", "", reset(&code)).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(call(&app, "POST", "/v1/sync", &t2, json!({ "cursor": 0 })).await.0, StatusCode::UNAUTHORIZED);

    assert_eq!(call(&app, "DELETE", "/v1/account", &t3, json!({ "auth": B })).await.0, StatusCode::FORBIDDEN);
    assert_eq!(call(&app, "DELETE", "/v1/account", &t3, json!({ "auth": A })).await.0, StatusCode::NO_CONTENT);
    let left: i64 = app.db.run(|c| Ok(c.query_row("SELECT (SELECT COUNT(*) FROM record) + (SELECT COUNT(*) FROM session) + (SELECT COUNT(*) FROM account)", [], |r| r.get(0))?)).await.unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn codes_and_passwords_cannot_be_guessed() {
    let app = server();
    call(&app, "POST", "/v1/register", "", json!({ "email": "a@b.es", "auth": A })).await;
    let code = mailed(&app).await;
    let bad = if code == "000000" { "000001" } else { "000000" };
    for _ in 0..5 { assert_eq!(call(&app, "POST", "/v1/confirm", "", json!({ "email": "a@b.es", "code": bad })).await.0, StatusCode::BAD_REQUEST); }
    // Once the attempts are used up, not even the right one.
    assert_eq!(call(&app, "POST", "/v1/confirm", "", json!({ "email": "a@b.es", "code": code })).await.0, StatusCode::BAD_REQUEST);
    let mut last = StatusCode::OK;
    for _ in 0..21 { last = call(&app, "POST", "/v1/login", "", json!({ "email": "a@b.es", "auth": A })).await.0; }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    for wrong in [json!({ "email": "sin-arroba", "auth": A }), json!({ "email": "a@b.es", "auth": "corta" })] { assert_eq!(call(&app, "POST", "/v1/register", "", wrong).await.0, StatusCode::BAD_REQUEST); }
}

#[tokio::test]
async fn newest_wins_and_accounts_are_apart() {
    let app = server();
    let (ana, luis) = (join(&app, "ana@correo.es").await, join(&app, "luis@correo.es").await);
    let first = sync(&app, &ana, 0, &[change("m/1", 10, "viejo"), change("m/2", 10, "otro")]).await;
    assert!(!first.reset && !first.more);
    sync(&app, &ana, first.cursor, &[change("m/1", 20, "nuevo")]).await;
    // An earlier change arrives late: it does not overwrite.
    let p = sync(&app, &ana, first.cursor, &[change("m/1", 15, "tarde")]).await;
    assert_eq!(p.changes, [change("m/1", 20, "nuevo")]);
    // Deleting leaves a record, so that it is deleted on the others too.
    let p = sync(&app, &ana, p.cursor, &[Change { deleted: true, ..change("m/2", 30, "resto") }]).await;
    assert_eq!(p.changes, [Change { deleted: true, ..change("m/2", 30, "") }]);
    // A clock running ahead is set to the server's time.
    let p = sync(&app, &ana, p.cursor, &[change("m/3", i64::MAX, "futuro")]).await;
    assert!(p.changes[0].updated <= db::now());
    let l = sync(&app, &luis, 0, &[]).await;
    assert!(l.changes.is_empty() && !l.reset);
    assert!(sync(&app, &luis, 99, &[]).await.reset);
    assert_eq!(call(&app, "POST", "/v1/sync", &ana, json!({ "cursor": 0, "changes": [{ "kind": "raro", "key": "a", "updated": 1 }] })).await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn sends_everything_in_pages() {
    let app = server();
    let t = join(&app, "ana@correo.es").await;
    let all: Vec<Change> = (0..2300).map(|i| change(&format!("m/{i}"), 5, "x")).collect();
    sync(&app, &t, 0, &all).await;
    let (mut cursor, mut n) = (0, 0);
    loop {
        let p = sync(&app, &t, cursor, &[]).await;
        (cursor, n) = (p.cursor, n + p.changes.len());
        if !p.more { break }
    }
    assert_eq!(n, 2300);
}

#[test]
fn daily_copies() {
    let dir = std::env::temp_dir().join(format!("lumbra-copias-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("backup-1.db"), "vieja").unwrap();
    let mut c = rusqlite::Connection::open_in_memory().unwrap();
    c.execute_batch("CREATE TABLE x(a); INSERT INTO x VALUES (7);").unwrap();
    crate::db::backup(&mut c, &dir).unwrap();
    crate::db::backup(&mut c, &dir).unwrap();
    let all: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.path()).collect();
    assert_eq!(all.len(), 1);
    assert_eq!(rusqlite::Connection::open(&all[0]).unwrap().query_row("SELECT a FROM x", [], |r| r.get::<_, i64>(0)).unwrap(), 7);
    std::fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn rooms_share_the_last_state() {
    let app = server();
    let room = |who: &str, more: Value| { let mut q = json!({ "room": A, "who": who.repeat(32), "name": who }); q.as_object_mut().unwrap().extend(more.as_object().unwrap().clone()); q };
    let ask = async |q: Value| call(&app, "POST", "/v1/room", "", q).await;
    // Without creating it, it does not exist.
    assert_eq!(ask(room("1", json!({}))).await, (StatusCode::BAD_REQUEST, json!({ "error": "sala" })));
    assert_eq!(ask(room("1", json!({ "create": true }))).await.1["people"], json!(["1"]));
    let two = ask(room("2", json!({}))).await.1;
    assert_eq!(two["people"], json!(["1", "2"]));
    // Whoever is waiting finds out as soon as someone else changes something.
    let start = std::time::Instant::now();
    let (heard, sent) = tokio::join!(ask(room("2", json!({ "seen": two["stamp"] }))), async { tokio::time::sleep(std::time::Duration::from_millis(60)).await; ask(room("1", json!({ "body": "hola" }))).await });
    assert_eq!((heard.1["body"].as_str(), heard.1["version"].as_u64(), sent.0), (Some("hola"), Some(1), StatusCode::OK));
    assert!(start.elapsed().as_secs() < 5);
    assert_eq!(ask(room("1", json!({ "body": "x".repeat(9000) }))).await.0, StatusCode::BAD_REQUEST);
    ask(room("1", json!({ "leave": true }))).await;
    assert_eq!(ask(room("2", json!({ "seen": 1 }))).await.1["people"], json!(["2"]));
    // With nobody in it, it disappears.
    ask(room("2", json!({ "leave": true }))).await;
    assert_eq!(ask(room("2", json!({}))).await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn only_our_website_may_call() {
    let app = server();
    let ask = async |method: &str, origin: &str| {
        let q = Request::builder().method(method).uri("/v1/login").header("origin", origin).header("content-type", "application/json").body(Body::from("{}")).unwrap();
        let r = router(app.clone()).oneshot(q).await.unwrap();
        (r.status(), r.headers().get("access-control-allow-origin").and_then(|v| v.to_str().ok()).map(String::from))
    };
    assert_eq!(ask("OPTIONS", "https://fosfo.tv").await, (StatusCode::NO_CONTENT, Some("https://fosfo.tv".into())));
    // Failures must also be readable from the website.
    assert_eq!(ask("POST", "https://fosfo.tv").await, (StatusCode::BAD_REQUEST, Some("https://fosfo.tv".into())));
    assert_eq!(ask("OPTIONS", "https://otra.example").await, (StatusCode::METHOD_NOT_ALLOWED, None));
}

async fn enter(app: &App, email: &str, device: &str) -> String { token(call(app, "POST", "/v1/login", "", json!({ "email": email, "auth": A, "device": device })).await.1) }
async fn sql(app: &App, q: &'static str) { app.db.run(move |c| Ok(c.execute_batch(q)?)).await.unwrap() }
async fn plan(app: &App, t: &str) -> Value { call(app, "POST", "/v1/plan", t, json!({})).await.1 }
async fn syncs(app: &App, t: &str) -> bool { call(app, "POST", "/v1/sync", t, json!({ "cursor": 0 })).await.0 == StatusCode::OK }

#[tokio::test]
async fn free_accounts_sync_two_devices() {
    let app = paying("");
    let pc = join(&app, "ana@correo.es").await;
    let (tv, phone, web) = (enter(&app, "ana@correo.es", "TV").await, enter(&app, "ana@correo.es", "Móvil").await, enter(&app, "ana@correo.es", "Web").await);
    // There is no limit during the trial.
    let v = plan(&app, &pc).await;
    assert_eq!((v["level"].as_str(), v["limit"].as_i64(), v["devices"].as_array().unwrap().len()), (Some("trial"), Some(0), 3));
    assert!(syncs(&app, &phone).await);
    let make = json!({ "room": A, "who": &A[..32], "create": true });
    assert_eq!(call(&app, "POST", "/v1/room", &pc, make.clone()).await.0, StatusCode::OK);
    sql(&app, "UPDATE account SET trial = 1").await;
    assert_eq!([syncs(&app, &pc).await, syncs(&app, &tv).await, syncs(&app, &phone).await, syncs(&app, &web).await], [true, true, false, true]);
    // Creating a room is for Plus, but joining is not.
    let other = json!({ "room": B, "who": &A[..32], "create": true });
    assert_eq!(call(&app, "POST", "/v1/room", &pc, other.clone()).await, (StatusCode::PAYMENT_REQUIRED, json!({ "error": "plan" })));
    assert_eq!(call(&app, "POST", "/v1/room", "", other).await.0, StatusCode::PAYMENT_REQUIRED);
    assert_eq!(call(&app, "POST", "/v1/room", "", json!({ "room": A, "who": &B[..32] })).await.0, StatusCode::OK);
    // One is removed and the next one gets in.
    let v = plan(&app, &web).await;
    let tv_id = v["devices"].as_array().unwrap().iter().find(|d| d["name"] == "TV").unwrap()["id"].clone();
    let v = call(&app, "POST", "/v1/device", &web, json!({ "device": tv_id })).await.1;
    assert_eq!((v["limit"].as_i64(), v["devices"][1]["name"].as_str(), v["devices"][1]["syncs"].as_bool()), (Some(2), Some("Móvil"), Some(true)));
    assert!(syncs(&app, &phone).await && !syncs(&app, &tv).await);
}

#[tokio::test]
async fn nothing_changes_with_plans_off() {
    let app = server();
    let pc = join(&app, "ana@correo.es").await;
    let (_, phone) = (enter(&app, "ana@correo.es", "TV").await, enter(&app, "ana@correo.es", "Móvil").await);
    assert!(syncs(&app, &phone).await);
    assert_eq!(plan(&app, &pc).await["on"], false);
    assert_eq!(call(&app, "POST", "/v1/checkout", &pc, json!({ "price": "plus_year" })).await.0, StatusCode::BAD_REQUEST);
    crate::plans::tend(&app).await.unwrap();
    assert!(!app.db.run(|c| Ok(c.query_row("SELECT trial > 0 FROM account", [], |r| r.get::<_, bool>(0))?)).await.unwrap(), "the trial cannot be used up early");
}

#[tokio::test]
async fn warns_once_before_the_trial_ends() {
    let app = paying("");
    let t = join(&app, "ana@correo.es").await;
    let kept = || if let mail::Mail::Kept(all) = &app.mail { all.lock().unwrap().len() } else { 0 };
    crate::plans::tend(&app).await.unwrap();
    assert_eq!(kept(), 0, "14 days are still left");
    app.db.run(|c| Ok(c.execute("UPDATE account SET trial = ?", [db::now() + 3 * 86_400_000 - 1000])?)).await.unwrap();
    crate::plans::tend(&app).await.unwrap();
    crate::plans::tend(&app).await.unwrap();
    assert_eq!(kept(), 1);
    let m = mailed(&app).await;
    for k in ["ends in 3 days", "account#buy-plus_year", "account#buy-plus_month", "account#buy-family_year", "account#buy-family_month", "will not be charged"] { assert!(m.contains(k), "{k}: {m}") }
    // Whoever is already paying receives nothing.
    app.db.run(|c| Ok(c.execute("UPDATE account SET reminded = 0, plan = 'plus', until = ?", [db::now() + 86_400_000])?)).await.unwrap();
    crate::plans::tend(&app).await.unwrap();
    assert_eq!(kept(), 0);
    assert_eq!(plan(&app, &t).await["level"], "plus");
}

#[tokio::test]
async fn a_family_has_five_people() {
    let app = paying("");
    let (ana, leo) = (join(&app, "ana@correo.es").await, join(&app, "leo@correo.es").await);
    let family = async |t: &str, q: Value| call(&app, "POST", "/v1/family", t, q).await;
    assert_eq!(family(&ana, json!({ "invite": "leo@correo.es" })).await.0, StatusCode::PAYMENT_REQUIRED);
    app.db.run(|c| Ok(c.execute("UPDATE account SET trial = 1, plan = CASE id WHEN 1 THEN 'family' ELSE '' END, until = ?", [db::now() + 86_400_000])?)).await.unwrap();
    assert_eq!(family(&ana, json!({ "invite": "ana@correo.es" })).await.0, StatusCode::BAD_REQUEST);
    for p in ["leo@correo.es", "b@c.es", "c@c.es", "d@c.es"] { assert_eq!(family(&ana, json!({ "invite": p })).await.0, StatusCode::OK); assert!(mailed(&app).await.starts_with("ana@correo.es invited you")) }
    assert_eq!(family(&ana, json!({ "invite": "e@c.es" })).await.1, json!({ "error": "familia" }));
    // Inviting is not enough: it has to be accepted, and only whoever was invited can.
    let v = plan(&app, &leo).await;
    assert_eq!((v["level"].as_str(), v["invites"][0]["from"].as_str()), (Some("free"), Some("ana@correo.es")));
    let eve = join(&app, "eve@correo.es").await;
    sql(&app, "UPDATE account SET trial = 1").await;
    assert_eq!(family(&eve, json!({ "accept": 1 })).await.1["level"], "free");
    assert_eq!(family(&leo, json!({ "accept": 1 })).await.1["level"], "member");
    assert_eq!(plan(&app, &ana).await["people"][0]["joined"], true);
    // Each one sees the others who have accepted, and nobody outside sees them.
    family(&ana, json!({ "remove": "d@c.es", "accept": 0 })).await;
    family(&ana, json!({ "invite": "eve@correo.es" })).await;
    assert_eq!((plan(&app, &ana).await["with"].clone(), plan(&app, &leo).await["with"].clone(), plan(&app, &eve).await["with"].clone()), (json!(["leo@correo.es"]), json!(["ana@correo.es"]), json!([])));
    family(&eve, json!({ "accept": 1 })).await;
    assert_eq!((plan(&app, &eve).await["with"].clone(), plan(&app, &ana).await["with"].clone()), (json!(["ana@correo.es", "leo@correo.es"]), json!(["leo@correo.es", "eve@correo.es"])));
    assert_eq!(family(&leo, json!({ "leave": true })).await.1["level"], "free");
    // Without the inviter's payment, it ends for everyone.
    family(&ana, json!({ "invite": "leo@correo.es" })).await;
    family(&leo, json!({ "accept": 1 })).await;
    sql(&app, "UPDATE account SET plan = ''").await;
    let v = plan(&app, &leo).await;
    assert_eq!((v["level"].as_str(), v["with"].clone()), (Some("free"), json!([])));
}

#[tokio::test]
async fn plus_is_for_two() {
    let app = paying("");
    let (ana, leo, eve) = (join(&app, "ana@correo.es").await, join(&app, "leo@correo.es").await, join(&app, "eve@correo.es").await);
    let family = async |t: &str, q: Value| call(&app, "POST", "/v1/family", t, q).await;
    let to = async |plan: &'static str| app.db.run(move |c| Ok(c.execute("UPDATE account SET trial = 1, plan = CASE id WHEN 1 THEN ? ELSE '' END, until = ?", rusqlite::params![plan, db::now() + 86_400_000])?)).await.unwrap();
    to("plus").await;
    assert_eq!(family(&ana, json!({ "invite": "leo@correo.es" })).await.1["seats"], 2);
    assert_eq!(family(&ana, json!({ "invite": "eve@correo.es" })).await.1, json!({ "error": "familia" }));
    let v = family(&leo, json!({ "accept": 1 })).await.1;
    assert_eq!((v["level"].as_str(), v["of"].as_str(), v["with"].clone()), (Some("member"), Some("plus"), json!(["ana@correo.es"])));
    // Going from Family to Plus keeps the first guests in, and going back does not require inviting again.
    to("family").await;
    app.db.run(|c| Ok(c.execute("UPDATE family SET invited = 1", [])?)).await.unwrap();
    family(&ana, json!({ "invite": "eve@correo.es" })).await;
    assert_eq!(family(&eve, json!({ "accept": 1 })).await.1["level"], "member");
    to("plus").await;
    assert_eq!((plan(&app, &leo).await["level"].clone(), plan(&app, &eve).await["level"].clone(), plan(&app, &eve).await["with"].clone(), plan(&app, &ana).await["with"].clone()), (json!("member"), json!("free"), json!([]), json!(["leo@correo.es"])));
    to("family").await;
    assert_eq!(plan(&app, &eve).await["with"], json!(["ana@correo.es", "leo@correo.es"]));
}

#[tokio::test]
async fn stripe_decides_who_has_paid() {
    use axum::{Json, Router, extract::{Path, State}, routing::{get, post}};
    use std::sync::Mutex;
    type Sub = Arc<Mutex<Value>>;
    let sub: Sub = Arc::new(Mutex::new(Value::Null));
    let asked: Arc<Mutex<String>> = Default::default();
    let (said, bye) = (asked.clone(), asked.clone());
    let fake = Router::new()
        .route("/v1/prices", get(|| async { Json(json!({ "data": [{ "id": "price_1" }] })) }))
        .route("/v1/checkout/sessions", post(move |b: String| async move { *said.lock().unwrap() = b; Json(json!({ "url": "https://checkout.stripe.com/x" })) }))
        .route("/v1/subscriptions/{id}", get(|State(s): State<Sub>, Path(_): Path<String>| async move { Json(s.lock().unwrap().clone()) }).delete(move |Path(id): Path<String>| async move { *bye.lock().unwrap() = format!("fin {id}"); Json(json!({})) }))
        .with_state(sub.clone());
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(l, fake).await });
    let app = paying(&base);
    let t = join(&app, "ana@correo.es").await;
    assert_eq!(call(&app, "POST", "/v1/checkout", &t, json!({ "price": "otra" })).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(call(&app, "POST", "/v1/checkout", &t, json!({ "price": "family_year" })).await.1["url"], "https://checkout.stripe.com/x");
    let q = asked.lock().unwrap().clone();
    assert!(q.contains("account%5D=1") && q.contains("customer_email=ana%40correo.es") && q.contains("managed_payments"), "{q}");
    let tell = async |sign: bool| {
        let body = json!({ "type": "customer.subscription.updated", "data": { "object": { "id": "sub_1", "status": "active" } } }).to_string();
        let at = db::now() / 1000;
        let tag = aws_lc_rs::hmac::sign(&aws_lc_rs::hmac::Key::new(aws_lc_rs::hmac::HMAC_SHA256, if sign { b"whsec_x" } else { b"whsec_y" }), format!("{at}.{body}").as_bytes());
        let r = Request::builder().method("POST").uri("/v1/stripe").header("stripe-signature", format!("t={at},v1={}", crate::accounts::hex(tag.as_ref()))).body(Body::from(body)).unwrap();
        router(app.clone()).oneshot(r).await.unwrap().status()
    };
    let end = db::now() / 1000 + 86_400;
    let set = |status: &str, cancel: bool| *sub.lock().unwrap() = json!({ "id": "sub_1", "status": status, "customer": "cus_1", "cancel_at_period_end": cancel, "metadata": { "account": "1" }, "items": { "data": [{ "current_period_end": end, "price": { "lookup_key": "family_year", "unit_amount": 3900, "recurring": { "interval": "year" } } }] } });
    set("active", false);
    assert_eq!(tell(false).await, StatusCode::BAD_REQUEST);
    assert_eq!(plan(&app, &t).await["level"], "trial", "a false event gives nothing");
    assert_eq!(tell(true).await, StatusCode::OK);
    let v = plan(&app, &t).await;
    assert_eq!((v["level"].as_str(), v["until"].as_i64(), v["cancels"].as_bool()), (Some("family"), Some(end * 1000), Some(false)));
    assert_eq!(call(&app, "POST", "/v1/checkout", &t, json!({ "price": "plus_year" })).await.1["error"], "suscrito");
    // Renewal notice: one, and none if already cancelled even if the Stripe event was lost.
    let kept = || if let mail::Mail::Kept(all) = &app.mail { all.lock().unwrap().len() } else { 0 };
    set("active", true);
    crate::plans::tend(&app).await.unwrap();
    assert_eq!((kept(), plan(&app, &t).await["cancels"].as_bool()), (0, Some(true)));
    set("active", false); tell(true).await;
    crate::plans::tend(&app).await.unwrap();
    crate::plans::tend(&app).await.unwrap();
    assert_eq!(kept(), 1);
    let m = mailed(&app).await;
    assert!(m.starts_with("Your Fosfo Family plan renews on ") && m.contains("charged 39 €"), "{m}");
    // Cancelled: it goes on until the end of the paid period.
    set("active", true); tell(true).await;
    let v = plan(&app, &t).await;
    assert_eq!((v["level"].as_str(), v["cancels"].as_bool()), (Some("family"), Some(true)));
    set("canceled", false); tell(true).await;
    assert_eq!(plan(&app, &t).await["level"], "trial");
    // Deleting the account stops the charges.
    set("active", false); tell(true).await;
    assert_eq!(call(&app, "DELETE", "/v1/account", &t, json!({ "auth": A })).await.0, StatusCode::NO_CONTENT);
    assert_eq!(*asked.lock().unwrap(), "fin sub_1");
}

#[tokio::test]
async fn a_gift_lasts_forever() {
    let app = paying("");
    let t = join(&app, "ana@correo.es").await;
    let gift = async |e: &'static str| app.db.run(move |c| crate::plans::gift(c, e)).await;
    assert!(!gift("nadie@correo.es").await.unwrap());
    app.db.run(|c| Ok(c.execute("UPDATE account SET plan = 'plus', until = ?, subscription = 'sub_1'", [db::now() + 86_400_000])?)).await.unwrap();
    assert!(gift("ana@correo.es").await.is_err(), "they would go on being charged");
    sql(&app, "UPDATE account SET plan = '', until = 0").await;
    assert!(gift("ana@correo.es").await.unwrap());
    crate::plans::tend(&app).await.unwrap();
    let v = plan(&app, &t).await;
    assert_eq!((v["level"].as_str(), v["forever"].as_bool(), v["limit"].as_i64()), (Some("family"), Some(true), Some(0)));
    assert_eq!(call(&app, "POST", "/v1/family", &t, json!({ "invite": "leo@correo.es" })).await.0, StatusCode::OK);
}
