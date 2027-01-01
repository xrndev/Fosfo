//! Plans: what each account has, payment with Stripe, the family and the devices.
//!
//! With `LUMBRA_PLANES` off there are no limits and nothing is charged. The player is free: this only decides on what goes through the server.
//! What a Stripe event says is not trusted: it only signals that the state of the subscription has to be asked for.
use crate::mail::Kind;
use crate::{App, Fail, accounts, bearer, db::now};
use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;

const DAY: i64 = 86_400_000;
const TRIAL: i64 = 14 * DAY;
/// How far in advance the end of the trial is announced.
const WARN: i64 = 3 * DAY;
/// Leeway after the end of the paid period: the event for the new payment may take a while.
const GRACE: i64 = 3 * DAY;
/// End of a gifted plan: never.
const FOREVER: i64 = 253_370_764_800_000;
pub const FREE_DEVICES: usize = 2;
/// People in each plan, counting whoever pays.
fn seats(l: Level) -> i64 { match l { Level::Plus => 2, Level::Family => 5, _ => 0 } }
/// Invitation `f` from account `a` with a running plan. If fewer fit than before, the first ones count. One parameter is missing: the moment.
const VALID: &str = "a.until + 259200000 > ? AND (SELECT COUNT(*) FROM family g WHERE g.owner = f.owner AND (g.invited, g.email) < (f.invited, f.email)) < CASE a.plan WHEN 'family' THEN 4 WHEN 'plus' THEN 1 ELSE 0 END";
const PRICES: [&str; 4] = ["plus_month", "plus_year", "family_month", "family_year"];
/// The website only looks things up: it does not use up a device.
const WEB: &str = "Web";

pub struct Plans { pub on: bool, pub key: Option<String>, pub hook: Option<String>, pub api: String, pub http: reqwest::Client }
impl Plans {
    pub fn from_env() -> Self {
        let var = |n: &str| std::env::var(n).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        Self { on: var("LUMBRA_PLANES").as_deref() == Some("1"), key: var("LUMBRA_STRIPE"), hook: var("LUMBRA_STRIPE_AVISOS"), api: "https://api.stripe.com".into(), http: reqwest::Client::new() }
    }
    async fn stripe(&self, method: reqwest::Method, path: &str, form: &[(&str, String)]) -> Result<Value, Fail> {
        let key = self.key.as_ref().ok_or(Fail::Bad("plan"))?;
        let mut q = self.http.request(method.clone(), format!("{}/v1/{path}", self.api)).basic_auth(key, None::<&str>).header("stripe-version", "2026-12-16.endive").timeout(Duration::from_secs(20));
        q = if method == reqwest::Method::GET { q.query(form) } else { q.form(form) };
        let fail = |e: String| { eprintln!("stripe: {e}"); Fail::Inside };
        let r = q.send().await.map_err(|e| fail(e.without_url().to_string()))?;
        let (status, v): (_, Value) = (r.status(), r.json().await.map_err(|e| fail(e.without_url().to_string()))?);
        if status.is_success() { Ok(v) } else { Err(fail(format!("{status} {}", v["error"]["message"].as_str().unwrap_or("?")))) }
    }
}

// ---- What each account has ----
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Level { Free, Trial, Plus, Family, /** They are in another person's family. */ Member }
impl Level { fn name(self) -> &'static str { match self { Self::Free => "free", Self::Trial => "trial", Self::Plus => "plus", Self::Family => "family", Self::Member => "member" } } }

pub fn level(c: &Connection, id: i64) -> Result<Level, Fail> {
    let t = now();
    let (plan, until, trial): (String, i64, i64) = c.query_row("SELECT plan, until, trial FROM account WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    if until + GRACE > t { match plan.as_str() { "family" => return Ok(Level::Family), "plus" => return Ok(Level::Plus), _ => {} } }
    Ok(if host(c, id)?.is_some() { Level::Member } else if trial > t { Level::Trial } else { Level::Free })
}
/// Who invited them, if their plan is still running: account, email and plan.
fn host(c: &Connection, id: i64) -> Result<Option<(i64, String, String)>, Fail> {
    Ok(c.prepare_cached(&format!("SELECT a.id, a.email, a.plan FROM family f JOIN account a ON a.id = f.owner WHERE f.member = ? AND {VALID}"))?.query_row([id, now()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?)
}
/// On the free plan the first devices to sign in sync. Whoever wants others removes the extra ones.
pub fn may_sync(c: &Connection, id: i64, token: &str) -> Result<(), Fail> {
    if level(c, id)? != Level::Free { return Ok(()) }
    let mine = accounts::sha(token);
    if synced(c, id)?.contains(&mine) || c.query_row("SELECT device = ? FROM session WHERE token = ?", params![WEB, mine], |r| r.get(0))? { Ok(()) } else { Err(Fail::Plan("aparatos")) }
}
fn synced(c: &Connection, id: i64) -> Result<Vec<Vec<u8>>, Fail> {
    Ok(c.prepare_cached("SELECT token FROM session WHERE account = ? AND device <> ? ORDER BY created, token LIMIT ?")?.query_map(params![id, WEB, FREE_DEVICES as i64], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
}
/// With the plans off nothing is recorded: the trial will start when they are turned on.
pub fn start_trial(c: &Connection) -> Result<(), Fail> { c.execute("UPDATE account SET trial = ? WHERE trial = 0", [now() + TRIAL])?; Ok(()) }

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Ask { price: String, device: String, invite: String, remove: String, accept: i64, leave: bool, lang: String }

fn me(h: &HeaderMap) -> Result<String, Fail> { bearer(h).map(Into::into).ok_or(Fail::Session) }

pub async fn plan(State(app): State<App>, h: HeaderMap) -> Result<Json<Value>, Fail> {
    let (token, on) = (me(&h)?, app.plans.on);
    app.db.run(move |c| { let id = accounts::account(c, &token)?; view(c, id, &token, on).map(Json) }).await
}
fn view(c: &Connection, id: i64, token: &str, on: bool) -> Result<Value, Fail> {
    let t = now();
    let level = level(c, id)?;
    let (email, until, trial, cancels, paid): (String, i64, i64, bool, bool) = c.query_row("SELECT email, until, trial, cancels, customer IS NOT NULL FROM account WHERE id = ?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?;
    let (mine, first) = (accounts::sha(token), synced(c, id)?);
    let free = on && level == Level::Free;
    let devices = c.prepare_cached("SELECT token, device, used FROM session WHERE account = ? AND device <> ? ORDER BY created, token")?.query_map(params![id, WEB], |r| {
        let k: Vec<u8> = r.get(0)?;
        Ok(json!({ "id": short(&k), "name": r.get::<_, String>(1)?, "used": r.get::<_, i64>(2)?, "here": k == mine, "syncs": !free || first.contains(&k) }))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    let people = c.prepare_cached("SELECT email, member IS NOT NULL FROM family WHERE owner = ? ORDER BY invited, email")?.query_map([id], |r| Ok(json!({ "email": r.get::<_, String>(0)?, "joined": r.get::<_, bool>(1)? })))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let invites = c.prepare_cached(&format!("SELECT f.owner, a.email FROM family f JOIN account a ON a.id = f.owner WHERE f.email = ? AND f.member IS NULL AND {VALID}"))?
        .query_map(params![email, t], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "from": r.get::<_, String>(1)? })))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let host = host(c, id)?;
    // Who they share a plan with, to show them when the app opens on a shared device: whoever invites them, and the guests of both.
    let mut with: Vec<String> = host.iter().map(|h| h.1.clone()).collect();
    for owner in host.iter().map(|h| h.0).chain([id]) {
        let guests = c.prepare_cached(&format!("SELECT m.email FROM family f JOIN account a ON a.id = f.owner JOIN account m ON m.id = f.member WHERE f.owner = ? AND f.member <> ? AND {VALID} ORDER BY f.invited, f.email"))?
            .query_map(params![owner, id, t], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
        for g in guests { if !with.contains(&g) { with.push(g) } }
    }
    Ok(json!({
        "on": on, "with": with, "level": level.name(), "until": match level { Level::Trial => trial, Level::Plus | Level::Family => until, _ => 0 }, "cancels": cancels, "paid": paid, "forever": matches!(level, Level::Plus | Level::Family) && until == FOREVER,
        "limit": if free { FREE_DEVICES } else { 0 }, "devices": devices, "people": people, "seats": seats(level), "invites": invites, "host": host.as_ref().map(|h| &h.1), "of": host.as_ref().map(|h| &h.2),
    }))
}
/// Points to a session without showing anything that could be used to sign in.
fn short(token: &[u8]) -> String { token.iter().take(8).map(|b| format!("{b:02x}")).collect() }

pub async fn drop_device(State(app): State<App>, h: HeaderMap, Json(q): Json<Ask>) -> Result<Json<Value>, Fail> {
    let (token, on) = (me(&h)?, app.plans.on);
    app.db.run(move |c| {
        let id = accounts::account(c, &token)?;
        let all: Vec<Vec<u8>> = c.prepare("SELECT token FROM session WHERE account = ?")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        if let Some(k) = all.iter().find(|k| short(k) == q.device && **k != accounts::sha(&token)) { c.execute("DELETE FROM session WHERE token = ?", [k])?; }
        view(c, id, &token, on).map(Json)
    }).await
}

// ---- Family ----
pub async fn family(State(app): State<App>, h: HeaderMap, Json(q): Json<Ask>) -> Result<Json<Value>, Fail> {
    let (token, on, app2) = (me(&h)?, app.plans.on, app.clone());
    let invite = if q.invite.is_empty() { None } else { Some(accounts::email(&q.invite)?) };
    let (v, letter) = app.db.run(move |c| {
        let id = accounts::account(c, &token)?;
        let mut letter = None;
        let tx = c.transaction()?;
        if let Some(to) = invite {
            let room = seats(level(&tx, id)?);
            if room == 0 { return Err(Fail::Plan("plan")) }
            let mine: String = tx.query_row("SELECT email FROM account WHERE id = ?", [id], |r| r.get(0))?;
            let n: i64 = tx.query_row("SELECT COUNT(*) FROM family WHERE owner = ? AND email <> ?", params![id, to], |r| r.get(0))?;
            if to == mine { return Err(Fail::Bad("correo")) }
            if n >= room - 1 { return Err(Fail::Bad("familia")) }
            if !app2.limits.allow(format!("invita:{id}"), 10, Duration::from_secs(86_400)) || !app2.limits.allow(format!("invitan:{to}"), 3, Duration::from_secs(86_400)) { return Err(Fail::Busy) }
            tx.execute("INSERT OR IGNORE INTO family(owner, email, invited) VALUES (?, ?, ?)", params![id, to, now()])?;
            letter = Some((to, mine));
        }
        if !q.remove.is_empty() { tx.execute("DELETE FROM family WHERE owner = ? AND email = ?", params![id, q.remove.trim().to_lowercase()])?; }
        if q.leave || q.accept != 0 { tx.execute("DELETE FROM family WHERE member = ?1 AND owner <> ?2", [id, q.accept])?; }
        if q.accept != 0 { tx.execute("UPDATE family SET member = ?1 WHERE owner = ?2 AND email = (SELECT email FROM account WHERE id = ?1)", [id, q.accept])?; }
        let v = view(&tx, id, &token, on)?;
        tx.commit()?;
        Ok((v, letter))
    }).await?;
    if let Some((to, from)) = letter { tokio::spawn(async move { app.mail.send(&to, Kind::Invite, "en", &from).await; }); }
    Ok(Json(v))
}

// ---- Stripe ----
pub async fn checkout(State(app): State<App>, h: HeaderMap, Json(q): Json<Ask>) -> Result<Json<Value>, Fail> {
    let token = me(&h)?;
    if !app.plans.on || !PRICES.contains(&q.price.as_str()) { return Err(Fail::Bad("plan")) }
    let (id, email, customer, own) = app.db.run(move |c| {
        let id = accounts::account(c, &token)?;
        Ok(c.query_row("SELECT id, email, customer, plan <> '' AND until + ? > ? FROM account WHERE id = ?", [GRACE, now(), id], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, bool>(3)?)))?)
    }).await?;
    // With a running subscription it is changed from the portal, so as not to pay for two.
    if own { return Err(Fail::Bad("suscrito")) }
    if !app.limits.allow(format!("compra:{id}"), 20, Duration::from_secs(3600)) { return Err(Fail::Busy) }
    let found = app.plans.stripe(reqwest::Method::GET, "prices", &[("lookup_keys[]", q.price), ("active", "true".into())]).await?;
    let price = found["data"][0]["id"].as_str().ok_or(Fail::Inside)?;
    let web = crate::web();
    let s = app.plans.stripe(reqwest::Method::POST, "checkout/sessions", &[
        ("mode", "subscription".into()), ("line_items[0][price]", price.into()), ("line_items[0][quantity]", "1".into()), ("managed_payments[enabled]", "true".into()),
        ("subscription_data[metadata][account]", id.to_string()), match customer { Some(c) => ("customer", c), None => ("customer_email", email) },
        ("locale", if q.lang == "es" { "es" } else { "en" }.into()), ("expires_at", (now() / 1000 + 3600).to_string()),
        ("success_url", format!("{web}/account#paid")), ("cancel_url", format!("{web}/account#plans")),
    ]).await?;
    Ok(Json(json!({ "url": s["url"] })))
}
/// Stripe portal for cancelling, changing the card and seeing the invoices.
pub async fn portal(State(app): State<App>, h: HeaderMap) -> Result<Json<Value>, Fail> {
    let token = me(&h)?;
    let customer: Option<String> = app.db.run(move |c| { let id = accounts::account(c, &token)?; Ok(c.query_row("SELECT customer FROM account WHERE id = ?", [id], |r| r.get(0))?) }).await?;
    let s = app.plans.stripe(reqwest::Method::POST, "billing_portal/sessions", &[("customer", customer.ok_or(Fail::Bad("plan"))?), ("return_url", format!("{}/account", crate::web()))]).await?;
    Ok(Json(json!({ "url": s["url"] })))
}
/// Stripe event. If something fails the answer is an error, and Stripe repeats it later.
pub async fn hook(State(app): State<App>, h: HeaderMap, body: String) -> Result<StatusCode, Fail> {
    let secret = app.plans.hook.as_deref().ok_or(Fail::Bad("firma"))?;
    let signature = h.get("stripe-signature").and_then(|v| v.to_str().ok()).unwrap_or("");
    if !signed(secret, signature, &body, now() / 1000) { return Err(Fail::Bad("firma")) }
    let v: Value = serde_json::from_str(&body).map_err(|_| Fail::Bad("datos"))?;
    if v["type"].as_str().is_some_and(|t| t.starts_with("customer.subscription.")) && let Some(id) = v["data"]["object"]["id"].as_str() { refresh(&app, id).await? }
    Ok(StatusCode::OK)
}
fn signed(secret: &str, header: &str, body: &str, now: i64) -> bool {
    use aws_lc_rs::hmac;
    let parts = || header.split(',').filter_map(|p| p.trim().split_once('='));
    let Some(t) = parts().find(|p| p.0 == "t").map(|p| p.1) else { return false };
    if t.parse::<i64>().is_ok_and(|t| (now - t).abs() <= 300) {
        let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
        let text = format!("{t}.{body}");
        return parts().filter(|p| p.0 == "v1").any(|p| accounts::unhex(p.1).is_some_and(|tag| hmac::verify(&key, text.as_bytes(), &tag).is_ok()));
    }
    false
}
/// Asks Stripe for the state of a subscription and records it.
async fn refresh(app: &App, subscription: &str) -> Result<(), Fail> {
    if !subscription.starts_with("sub_") || !subscription.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') { return Err(Fail::Bad("datos")) }
    let s = app.plans.stripe(reqwest::Method::GET, &format!("subscriptions/{subscription}"), &[]).await?;
    app.db.run(move |c| apply(c, &s)).await
}
fn apply(c: &Connection, s: &Value) -> Result<(), Fail> {
    let (Some(id), Some(account)) = (s["id"].as_str(), s["metadata"]["account"].as_str().and_then(|a| a.parse::<i64>().ok())) else { return Ok(()) };
    let item = &s["items"]["data"][0];
    let plan = match item["price"]["lookup_key"].as_str().unwrap_or("") { k if k.starts_with("family") => "family", k if k.starts_with("plus") => "plus", k => { eprintln!("stripe: unknown price {k:?} in {id}"); return Err(Fail::Inside) } };
    if matches!(s["status"].as_str(), Some("active" | "trialing" | "past_due")) {
        let until = item["current_period_end"].as_i64().ok_or(Fail::Inside)? * 1000;
        let cancels = s["cancel_at_period_end"] == true || s["cancel_at"].is_number();
        c.execute("UPDATE account SET plan = ?, until = ?, cancels = ?, customer = ?, subscription = ?, yearly = ?, cents = ? WHERE id = ? AND until <> ?", params![plan, until, cancels, s["customer"].as_str(), id, item["price"]["recurring"]["interval"] == "year", item["price"]["unit_amount"].as_i64().unwrap_or(0), account, FOREVER])?;
    } else {
        // An old one that ends does not remove the new one.
        c.execute("UPDATE account SET plan = '', until = 0, cancels = 0 WHERE id = ? AND subscription = ?", params![account, id])?;
    }
    Ok(())
}
/// Before deleting an account: without it nobody could cancel, and it would go on being charged.
pub async fn stop_paying(app: &App, account: i64) -> Result<(), Fail> {
    let s: Option<String> = app.db.run(move |c| Ok(c.query_row("SELECT subscription FROM account WHERE id = ? AND plan <> ''", [account], |r| r.get(0)).optional()?.flatten())).await?;
    if let Some(s) = s { app.plans.stripe(reqwest::Method::DELETE, &format!("subscriptions/{s}"), &[]).await?; }
    Ok(())
}

/// Family for life, without charge. False if there is no account with that email. Anyone paying must cancel first: otherwise they would go on being charged.
pub fn gift(c: &Connection, email: &str) -> Result<bool, Fail> {
    let paying: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM account WHERE email = ? AND plan <> '' AND until <> ?)", params![email, FOREVER], |r| r.get(0))?;
    if paying { return Err(Fail::Bad("suscrito")) }
    Ok(c.execute("UPDATE account SET plan = 'family', until = ?, cancels = 0, subscription = NULL, yearly = 0 WHERE email = ?", params![FOREVER, email])? > 0)
}

/// Every hour: starts the trials, warns of those ending and reviews what has expired, in case a Stripe event was lost.
pub async fn tend(app: &App) -> Result<(), Fail> {
    if !app.plans.on { return Ok(()) }
    let (letters, old) = app.db.run(|c| {
        start_trial(c)?;
        let t = now();
        let near: Vec<(i64, String, i64)> = c.prepare("SELECT id, email, trial FROM account WHERE reminded = 0 AND trial > ? AND trial <= ?")?.query_map([t, t + WARN], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut letters = vec![];
        for (id, email, trial) in near {
            // Recorded before sending: better to lose one than to send it every hour.
            c.execute("UPDATE account SET reminded = 1 WHERE id = ?", [id])?;
            if level(c, id)? == Level::Trial { letters.push((email, ((trial - t + DAY / 2) / DAY).max(1))) }
        }
        let old: Vec<String> = c.prepare("SELECT subscription FROM account WHERE plan <> '' AND until < ? AND subscription IS NOT NULL")?.query_map([t], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok((letters, old))
    }).await?;
    for (to, days) in letters { app.mail.send(&to, Kind::Trial, "en", &days.to_string()).await; }
    for s in old { let _ = refresh(app, &s).await; }
    renewals(app).await
}
/// The law requires notice fifteen days before renewing. It starts at twenty and repeats every hour until the email goes out.
async fn renewals(app: &App) -> Result<(), Fail> {
    const DUE: &str = "plan <> '' AND yearly = 1 AND cancels = 0 AND noticed <> until AND until > ?1 AND until <= ?1 + 20 * 86400000 AND subscription IS NOT NULL";
    let due: Vec<(i64, String)> = app.db.run(|c| Ok(c.prepare(&format!("SELECT id, subscription FROM account WHERE {DUE}"))?.query_map([now()], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)).await?;
    for (id, subscription) in due {
        // They may have cancelled without the event arriving.
        if refresh(app, &subscription).await.is_err() { continue }
        let found: Option<(String, String, i64, i64)> = app.db.run(move |c| Ok(c.query_row(&format!("SELECT email, plan, until, cents FROM account WHERE id = ?2 AND {DUE}"), [now(), id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?)).await?;
        let Some((to, plan, until, cents)) = found else { continue };
        let price = if cents % 100 == 0 { format!("{} €", cents / 100) } else { format!("{}.{:02} €", cents / 100, cents % 100) };
        let data = format!("{}|{}|{price}", if plan == "family" { "Family" } else { "Plus" }, date(until));
        if app.mail.send(&to, Kind::Renewal, "en", &data).await { app.db.run(move |c| { c.execute("UPDATE account SET noticed = ? WHERE id = ?", [until, id])?; Ok(()) }).await? }
    }
    Ok(())
}
/// "5 January 2028", in universal time.
fn date(ms: i64) -> String {
    let z = ms.div_euclid(DAY) + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 2 } else { mp - 10 });
    let names = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    format!("{day} {} {}", names[month as usize], yoe + era * 400 + i64::from(month < 2))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates() {
        for (s, d) in [(0, "1 January 1970"), (1_830_190_598, "30 December 2027"), (1_835_395_200, "29 February 2028"), (1_830_297_600, "1 January 2028")] { assert_eq!(date(s * 1000), d) }
    }
    #[test]
    fn only_stripe_signs() {
        use aws_lc_rs::hmac;
        let sign = |t: i64| accounts::hex(hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, b"whsec_x"), format!("{t}.{{}}").as_bytes()).as_ref());
        let header = |t: i64| format!("t={t},v1=00ff,v1={}", sign(t));
        assert!(signed("whsec_x", &header(1000), "{}", 1100));
        assert!(!signed("whsec_x", &header(1000), "{}", 2000), "repetido más tarde");
        assert!(!signed("whsec_x", &header(1000), "{ }", 1100), "cambiado");
        assert!(!signed("whsec_y", &header(1000), "{}", 1100));
        for bad in ["", "t=1000", "v1=aa", "t=x,v1=aa", "t=1000,v1=ñ"] { assert!(!signed("whsec_x", bad, "{}", 1000), "{bad}") }
    }
}
