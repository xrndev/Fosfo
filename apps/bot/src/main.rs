//! Telegram bot of the Fosfo community: creates the group's topics, answers commands and keeps out spam and private keys.
//!
//! Environment: `BOT_TOKEN` (from @BotFather), `BOT_DATA` (state file) and `BOT_RELEASED=1` once there are downloads. `BOT_API` points to a pretend Telegram in tests.
//! It serves a single group: the first one where an admin sends /setup.
mod texts;

use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use texts::*;

const DAY: i64 = 86_400;
const WARNINGS: i64 = 3;

fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) }
fn escape(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;") }

struct Bot { http: reqwest::Client, api: String, token: String, name: String, id: i64, file: String, state: Value, recent: HashMap<(i64, i64, String), i64>, released: bool, pause: Duration }

impl Bot {
    /// When Telegram asks to slow down, waits and tries once more.
    async fn call(&self, method: &str, body: Value) -> Result<Value, String> {
        let r = self.once(method, &body).await;
        let Some(wait) = r.as_ref().err().and_then(|e| e.rsplit_once("retry after ")).and_then(|(_, s)| s.trim().parse::<u64>().ok()) else { return r };
        tokio::time::sleep(Duration::from_secs(wait.min(90) + 1)).await;
        self.once(method, &body).await
    }
    async fn once(&self, method: &str, body: &Value) -> Result<Value, String> {
        let url = format!("{}/bot{}/{method}", self.api, self.token);
        // The address carries the token: it must not reach the log.
        let r = self.http.post(url).json(body).send().await.map_err(|e| e.without_url().to_string())?;
        let v: Value = r.json().await.map_err(|e| e.without_url().to_string())?;
        if v["ok"] == true { Ok(v["result"].clone()) } else {
            Err(format!("{method}: {}", v["description"].as_str().unwrap_or("?")))
        }
    }
    /// For what may fail without consequences.
    async fn tell(&self, method: &str, body: Value) -> Option<Value> { self.call(method, body).await.map_err(|e| eprintln!("{e}")).ok() }
    async fn say(&self, chat: i64, topic: i64, reply: i64, html: &str, buttons: Value) -> Option<Value> {
        let mut b = json!({ "chat_id": chat, "text": html, "parse_mode": "HTML", "link_preview_options": { "is_disabled": true } });
        if topic != 0 { b["message_thread_id"] = topic.into() }
        if reply != 0 { b["reply_parameters"] = json!({ "message_id": reply, "allow_sending_without_reply": true }) }
        if !buttons.is_null() { b["reply_markup"] = json!({ "inline_keyboard": buttons }) }
        self.tell("sendMessage", b).await
    }
    fn save(&self) {
        let part = format!("{}.part", self.file);
        if let Err(e) = std::fs::write(&part, self.state.to_string()).and_then(|()| std::fs::rename(&part, &self.file)) { eprintln!("state: {e}") }
    }
    fn group(&self) -> i64 { self.state["group"].as_i64().unwrap_or(0) }
    fn topic(&self, key: &str) -> i64 { self.state["topics"][key].as_i64().unwrap_or(0) }
    /// Address of a topic. Private groups drop the -100 their id starts with.
    fn link(&self, key: &str) -> Option<String> {
        let t = self.topic(key);
        if t == 0 { return None }
        Some(match self.state["username"].as_str() { Some(u) => format!("https://t.me/{u}/{t}"), None => format!("https://t.me/c/{}/{t}", self.group().to_string().strip_prefix("-100")?) })
    }
    /// While the repository is private its address would lead nowhere: the profile is linked instead.
    fn github(&self) -> &'static str { if self.released { "https://github.com/xrndev/Fosfo" } else { "https://github.com/xrndev" } }
    fn doors(&self) -> Value { json!([[{ "text": "🌐 Website", "url": "https://fosfo.tv" }, { "text": "💻 GitHub", "url": self.github() }]]) }
    /// Doors to the website and GitHub, with a topic below.
    fn doors_and(&self, text: &str, key: &str) -> Value {
        let mut b = self.doors();
        if let (Some(b), Some(url)) = (b.as_array_mut(), self.link(key)) { b.push(json!([{ "text": text, "url": url }])) }
        b
    }
    fn button(&self, text: &str, key: &str) -> Value { self.link(key).map_or(Value::Null, |url| json!([[{ "text": text, "url": url }]])) }

    async fn is_admin(&self, m: &Value) -> bool {
        let chat = m["chat"]["id"].as_i64().unwrap_or(0);
        // An anonymous admin writes as the group itself.
        if m["sender_chat"]["id"].as_i64() == Some(chat) { return true }
        self.may(chat, m["from"]["id"].as_i64().unwrap_or(0)).await
    }
    async fn may(&self, chat: i64, user: i64) -> bool {
        self.call("getChatMember", json!({ "chat_id": chat, "user_id": user })).await.is_ok_and(|r| matches!(r["status"].as_str(), Some("creator" | "administrator")))
    }

    /// What /setup writes: when it changes, the group is brought up to date on starting.
    fn edition(&self) -> String {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        (WELCOME, FAQ, MENU, self.released).hash(&mut h);
        for t in &TOPICS { (t.name, t.icon, t.intro).hash(&mut h) }
        format!("{:x}", h.finish())
    }
    /// Edits the pinned message, or posts and pins it again if someone deleted it.
    async fn keep(&mut self, chat: i64, topic: i64, key: &str, html: &str, buttons: Value) {
        if let Some(id) = self.state["pins"][key].as_i64() {
            let mut b = json!({ "chat_id": chat, "message_id": id, "text": html, "parse_mode": "HTML", "link_preview_options": { "is_disabled": true } });
            if !buttons.is_null() { b["reply_markup"] = json!({ "inline_keyboard": buttons }) }
            match self.call("editMessageText", b).await {
                Ok(_) => return,
                Err(e) if e.contains("not modified") => return,
                // Any other failure, such as the network, must not leave two copies.
                Err(e) if !(e.contains("not found") || e.contains("MESSAGE_ID_INVALID") || e.contains("can't be edited")) => { eprintln!("{e}"); return }
                Err(_) => {}
            }
        }
        let Some(p) = self.say(chat, topic, 0, html, buttons).await else { return };
        self.pin(chat, &p).await;
        self.state["pins"][key] = p["message_id"].clone();
        self.save();
        // Telegram allows about 20 messages a minute in a group.
        tokio::time::sleep(self.pause).await;
    }
    async fn setup(&mut self, chat: i64) -> Result<String, String> {
        let info = self.call("getChat", json!({ "chat_id": chat })).await?;
        if info["is_forum"] != true { return Err("Turn on Topics first: Edit group › Topics.".into()) }
        let me = self.call("getChatMember", json!({ "chat_id": chat, "user_id": self.id })).await?;
        for (right, name) in [("can_manage_topics", "Manage topics"), ("can_pin_messages", "Pin messages"), ("can_delete_messages", "Delete messages"), ("can_restrict_members", "Ban users")] {
            if me[right] != true { return Err(format!("I need to be an admin with the right \"{name}\".")) }
        }
        self.state["group"] = chat.into();
        self.state["username"] = info["username"].clone();
        self.save();
        let icons = self.tell("getForumTopicIconStickers", json!({})).await.unwrap_or_default();
        let icon = |t: &Topic| icons.as_array().into_iter().flatten().find(|s| s["emoji"].as_str().is_some_and(|e| plain(e) == plain(t.icon))).map_or(Value::Null, |s| s["custom_emoji_id"].clone());
        let mut made = 0;
        for t in &TOPICS {
            if self.topic(t.key) != 0 {
                let mut b = json!({ "chat_id": chat, "message_thread_id": self.topic(t.key), "name": t.name });
                if let Some(i) = icon(t).as_str() { b["icon_custom_emoji_id"] = i.into() }
                if let Err(e) = self.call("editForumTopic", b).await && !e.contains("NOT_MODIFIED") { eprintln!("{e}") }
                continue
            }
            let mut b = json!({ "chat_id": chat, "name": t.name, "icon_color": t.color });
            if let Some(i) = icon(t).as_str() { b["icon_custom_emoji_id"] = i.into() }
            let r = self.call("createForumTopic", b).await?;
            let id = r["message_thread_id"].as_i64().ok_or("no topic id")?;
            // Saved at once: if something fails later, it is not created twice.
            self.state["topics"][t.key] = id.into();
            self.save();
            made += 1;
            if t.closed { self.tell("closeForumTopic", json!({ "chat_id": chat, "message_thread_id": id })).await; }
            tokio::time::sleep(self.pause).await;
        }
        for t in &TOPICS {
            let id = self.topic(t.key);
            // The last one pinned is the one shown on top: the rules go after the questions.
            if t.key == "rules" { self.keep(chat, id, "faq", FAQ, Value::Null).await }
            let buttons = if t.key == "development" { json!([[{ "text": "💻 GitHub", "url": self.github() }]]) } else if t.key == "news" { self.doors() } else { Value::Null };
            self.keep(chat, id, t.key, t.intro, buttons).await;
        }
        let welcome = WELCOME.replace("{github}", self.github().trim_start_matches("https://")).replace("{topics}", &self.topics());
        self.keep(chat, 0, "general", &welcome, self.doors_and("📝 Rules and FAQ", "rules")).await;
        let menu: Vec<Value> = MENU.iter().map(|(c, d)| json!({ "command": c, "description": d })).collect();
        self.tell("setMyCommands", json!({ "commands": menu })).await;
        self.tell("setMyShortDescription", json!({ "short_description": "Help and news for the Fosfo community. fosfo.tv" })).await;
        self.tell("setMyDescription", json!({ "description": "I answer questions about Fosfo, the fast and native video player, and look after its community group." })).await;
        self.tell("setChatDescription", json!({ "chat_id": chat, "description": "Community of Fosfo, a fast, native and open source video player. Help, bugs, ideas and news. Fosfo includes no content. fosfo.tv" })).await;
        self.state["edition"] = self.edition().into();
        self.save();
        Ok(format!("Ready. {made} new topics, {} in all. Admin commands: /admin", TOPICS.len()))
    }
    async fn pin(&self, chat: i64, message: &Value) { self.tell("pinChatMessage", json!({ "chat_id": chat, "message_id": message["message_id"], "disable_notification": true })).await; }

    async fn status(&self) -> String {
        let up = async |url: &str| self.http.get(url).timeout(Duration::from_secs(8)).send().await.is_ok_and(|r| r.status().is_success());
        let (web, accounts) = tokio::join!(up("https://fosfo.tv/"), up("https://account.fosfo.tv/health"));
        let mark = |ok| if ok { "🟢 Working" } else { "🔴 Not responding" };
        format!("<b>Status</b>\nWebsite: {}\nAccounts and sync: {}", mark(web), mark(accounts))
    }
    fn topics(&self) -> String {
        let about = |k| match k { "news" => "announcements", "rules" => "read this first", "help" => "questions", "bugs" => "something is broken", "ideas" => "suggestions", "translations" => "fix a text", _ => "code" };
        let lines: Vec<String> = TOPICS.iter().map(|t| match self.link(t.key) { Some(l) => format!("{} <a href=\"{l}\">{}</a> · {}", t.icon, t.name, about(t.key)), None => format!("{} {} · {}", t.icon, t.name, about(t.key)) }).collect();
        format!("<b>Where to post</b>\n{}", lines.join("\n"))
    }
    async fn answer(&self, command: &str) -> Option<(String, Value)> {
        let web = |text: &str, url: &str| json!([[{ "text": text, "url": url }]]);
        Some(match command {
            "start" | "help" => (format!("Hi! I look after the Fosfo community.\n\n{}", MENU.iter().skip(1).map(|(c, d)| format!("/{c} · {d}")).collect::<Vec<_>>().join("\n")), self.doors()),
            "topics" => (self.topics(), Value::Null),
            "rules" => (RULES.into(), Value::Null),
            "faq" => (FAQ.into(), Value::Null),
            "download" if self.released => ("Fosfo for Windows, Android, Android TV and Fire TV. On a TV, type <b>fosfo.tv/tv</b> in the browser or in Downloader.\n\n<b>We need testers for Linux and Mac:</b> the files are there too.\n\nOnly download it from our website.".into(), web("Download", "https://fosfo.tv/#devices")),
            "download" => ("Fosfo is not out yet. It will be announced in News, and you can try the demo on the website. If anyone offers you a download elsewhere, it is not ours.".into(), web("Try the demo", "https://fosfo.tv/#demo")),
            "bug" => (BUG.into(), self.button("Open Bugs", "bugs")),
            "idea" => (IDEA.into(), self.button("Open Ideas", "ideas")),
            "translate" => (TRANSLATE.into(), self.button("Open Translations", "translations")),
            "status" => (self.status().await, Value::Null),
            "donate" => ("Fosfo is free and has no ads. A donation is optional and does not unlock anything.".into(), web("Buy me a coffee", "https://buymeacoffee.com/xrndev")),
            "privacy" => (PRIVACY.into(), web("Privacy", "https://fosfo.tv/privacy")),
            _ => return None,
        })
    }

    /// Admin orders. `None`: it was not one of them.
    async fn order(&mut self, command: &str, rest: &str, m: &Value) -> Option<String> {
        if !matches!(command, "setup" | "admin" | "news" | "warn" | "mute" | "unmute" | "ban" | "del") { return None }
        if !self.is_admin(m).await { return Some("That command is only for admins.".into()) }
        let chat = m["chat"]["id"].as_i64()?;
        match command {
            "setup" => return Some(self.setup(chat).await.unwrap_or_else(|e| e)),
            "admin" => return Some(ADMIN.into()),
            "news" => {
                if rest.is_empty() { return Some("Write the text after the command: /news Version 1.0 is out".into()) }
                let Some(p) = self.say(chat, self.topic("news"), 0, &escape(rest), Value::Null).await else { return Some("It could not be posted.".into()) };
                self.pin(chat, &p).await;
                return Some("Posted in News.".into());
            }
            _ => {}
        }
        let target = &m["reply_to_message"];
        // In a topic, a message that replies to nobody points to the topic's own first message.
        if target.is_null() || !target["forum_topic_created"].is_null() { return Some("Use it as a reply to the person's message.".into()) }
        let (user, message) = (target["from"]["id"].as_i64()?, target["message_id"].as_i64()?);
        let who = escape(target["from"]["first_name"].as_str().unwrap_or("Someone"));
        if command == "del" { self.tell("deleteMessage", json!({ "chat_id": chat, "message_id": message })).await; return Some(String::new()) }
        if user == self.id || target["sender_chat"]["id"].as_i64() == Some(chat) || self.may(chat, user).await { return Some("Not to an admin.".into()) }
        let done = match command {
            "warn" => {
                let n = self.state["warnings"][user.to_string()].as_i64().unwrap_or(0) + 1;
                self.state["warnings"][user.to_string()] = (n % WARNINGS).into();
                self.save();
                if n >= WARNINGS { self.mute(chat, user, DAY).await.map(|()| format!("{who}: third warning, muted for a day.")) }
                else { Ok(format!("{who}: warning {n} of {WARNINGS}.{} Please read /rules.", if rest.is_empty() { String::new() } else { format!(" {}", escape(rest)) })) }
            }
            "mute" => {
                let Some(s) = span(if rest.is_empty() { "1d" } else { rest }) else { return Some("Use a time such as 30m, 2h or 7d.".into()) };
                self.mute(chat, user, s).await.map(|()| format!("{who} is muted for {}.", if rest.is_empty() { "1d" } else { rest }))
            }
            "unmute" => self.call("restrictChatMember", json!({ "chat_id": chat, "user_id": user, "permissions": permissions(true) })).await.map(|_| format!("{who} can write again.")),
            _ => self.call("banChatMember", json!({ "chat_id": chat, "user_id": user })).await.map(|_| format!("{who} is banned.")),
        };
        Some(done.unwrap_or_else(|e| { eprintln!("{e}"); "Telegram did not allow it.".into() }))
    }
    async fn mute(&self, chat: i64, user: i64, seconds: i64) -> Result<(), String> {
        self.call("restrictChatMember", json!({ "chat_id": chat, "user_id": user, "permissions": permissions(false), "until_date": now() + seconds })).await.map(drop)
    }

    /// Deletes messages with keys or lists, and links from people who have just arrived.
    async fn guard(&self, m: &Value) -> bool {
        let chat = m["chat"]["id"].as_i64().unwrap_or(0);
        let user = m["from"]["id"].as_i64().unwrap_or(0);
        let secret = has_secret(&words(m));
        let new = self.state["joined"][user.to_string()].as_i64().is_some_and(|t| now() - t < DAY);
        if !(secret || new && has_link(m)) || self.is_admin(m).await { return false }
        self.tell("deleteMessage", json!({ "chat_id": chat, "message_id": m["message_id"] })).await;
        let who = escape(m["from"]["first_name"].as_str().unwrap_or("Hi"));
        let why = if secret { "I deleted your message: it had an add-on address, a list or a torrent link. They are not allowed here, and they often contain your private key. If it had one, change it." }
            else { "I deleted your message: links are not allowed during your first day here, to stop spam. You can post it without the link." };
        self.say(chat, m["message_thread_id"].as_i64().unwrap_or(0), 0, &format!("{who}, {why}"), Value::Null).await;
        true
    }
    async fn welcome(&mut self, m: &Value) {
        let Some(people) = m["new_chat_members"].as_array() else { return };
        let people: Vec<&Value> = people.iter().filter(|p| p["is_bot"] != true).collect();
        if people.is_empty() { return }
        let t = now();
        if let Some(j) = self.state["joined"].as_object_mut() { j.retain(|_, v| v.as_i64().is_some_and(|v| t - v < DAY)) }
        for p in &people { self.state["joined"][p["id"].to_string()] = t.into() }
        self.save();
        // One greeting at a time: the previous one goes away.
        let chat = self.group();
        if let Some(old) = self.state["greeting"].as_i64() { self.tell("deleteMessage", json!({ "chat_id": chat, "message_id": old })).await; }
        let names: Vec<String> = people.iter().take(5).map(|p| escape(p["first_name"].as_str().unwrap_or("friend"))).collect();
        let text = format!("Welcome, {}! 👋\nPlease read the rules, and use /topics to see where to post.\n\n🌐 fosfo.tv\n💻 {}", names.join(", "), self.github().trim_start_matches("https://"));
        let sent = self.say(chat, m["message_thread_id"].as_i64().unwrap_or(0), 0, &text, self.doors_and("📝 Rules and FAQ", "rules")).await;
        self.state["greeting"] = sent.map_or(Value::Null, |s| s["message_id"].clone());
        self.save();
    }

    async fn message(&mut self, m: &Value, edited: bool) {
        let Some(chat) = m["chat"]["id"].as_i64() else { return };
        let private = m["chat"]["type"] == "private";
        let ours = chat == self.group();
        if ours && !m["new_chat_members"].is_null() { return self.welcome(m).await }
        if ours && self.guard(m).await || edited { return }
        let Some((command, rest)) = m["text"].as_str().and_then(|t| parse(t, &self.name)) else { return };
        // Only its group and private chats; in any other group it only listens to /setup, and only until it has one.
        if !private && !ours && (command != "setup" || self.group() != 0) { return }
        let topic = if m["is_topic_message"] == true { m["message_thread_id"].as_i64().unwrap_or(0) } else { 0 };
        let id = m["message_id"].as_i64().unwrap_or(0);
        if !private && let Some(said) = self.order(&command, rest, m).await {
            if !said.is_empty() { self.say(chat, topic, id, &said, Value::Null).await; }
            return;
        }
        // The same question in the same place is not answered twice within half a minute.
        let t = now();
        self.recent.retain(|_, v| t - *v < 30);
        if !private && self.recent.insert((chat, topic, command.clone()), t).is_some() { return }
        if let Some((text, buttons)) = self.answer(&command).await { self.say(chat, topic, id, &text, buttons).await; }
    }
}

/// An emoji without the mark that asks for its coloured version: Telegram does not always send it.
fn plain(e: &str) -> String { e.replace('\u{fe0f}', "") }
fn permissions(yes: bool) -> Value {
    let mut p = json!({});
    for k in ["can_send_messages", "can_send_audios", "can_send_documents", "can_send_photos", "can_send_videos", "can_send_video_notes", "can_send_voice_notes", "can_send_polls", "can_send_other_messages", "can_add_web_page_previews", "can_invite_users"] { p[k] = yes.into() }
    p
}
/// "30m", "2h" or "7d", in seconds. Telegram takes less than 30 s or more than a year as forever.
fn span(s: &str) -> Option<i64> {
    let s = s.trim();
    let (n, unit) = s.split_at_checked(s.len().checked_sub(1)?)?;
    let n: i64 = n.parse().ok().filter(|n| (1..=10_000).contains(n))?;
    let secs = n * match unit { "m" => 60, "h" => 3600, "d" => DAY, _ => return None };
    (secs <= 365 * DAY).then_some(secs)
}
/// Command and what follows it. `None` if it is not a command, or is for another bot.
fn parse<'a>(text: &'a str, me: &str) -> Option<(String, &'a str)> {
    let text = text.strip_prefix('/')?;
    let (first, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    let (command, to) = first.split_once('@').unwrap_or((first, me));
    to.eq_ignore_ascii_case(me).then(|| (command.to_lowercase(), rest.trim()))
}
/// Text of a message with the addresses hidden behind words.
fn words(m: &Value) -> String {
    let mut all = format!("{} {}", m["text"].as_str().unwrap_or(""), m["caption"].as_str().unwrap_or(""));
    for e in entities(m) { if let Some(u) = e["url"].as_str() { all.push(' '); all.push_str(u) } }
    all.to_lowercase()
}
fn entities(m: &Value) -> impl Iterator<Item = &Value> { ["entities", "caption_entities"].into_iter().filter_map(|k| m[k].as_array()).flatten() }
fn has_link(m: &Value) -> bool { entities(m).any(|e| matches!(e["type"].as_str(), Some("url" | "text_link"))) }
fn has_secret(text: &str) -> bool {
    ["magnet:?", "stremio://"].iter().any(|k| text.contains(k))
        || text.split_whitespace().any(|w| w.contains("://") && (w.contains("manifest.json") || w.contains(".m3u") || w.contains("get.php?") || w.contains("xmltv.php") || w.contains(".torrent") || w.contains("username=") && w.contains("password=")))
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let var = |n: &str| std::env::var(n).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let Some(token) = var("BOT_TOKEN") else { eprintln!("BOT_TOKEN is missing"); std::process::exit(1) };
    let file = var("BOT_DATA").unwrap_or_else(|| "bot.json".into());
    // A damaged file stops the bot: starting from scratch would create every topic again.
    let state = match std::fs::read_to_string(&file) {
        Ok(s) => match serde_json::from_str(&s) { Ok(v) => v, Err(e) => { eprintln!("{file}: {e}"); std::process::exit(1) } },
        Err(_) => json!({ "topics": {}, "joined": {}, "warnings": {} }),
    };
    let http = reqwest::Client::builder().timeout(Duration::from_secs(70)).build().expect("http client");
    let api = var("BOT_API").unwrap_or_else(|| "https://api.telegram.org".into());
    let pause = Duration::from_millis(if var("BOT_API").is_some() { 10 } else { 3000 });
    let mut bot = Bot { http, api, token, name: String::new(), id: 0, file, state, recent: HashMap::new(), released: var("BOT_RELEASED").as_deref() == Some("1"), pause };
    loop {
        match bot.call("getMe", json!({})).await {
            Ok(me) => { bot.name = me["username"].as_str().unwrap_or("").into(); bot.id = me["id"].as_i64().unwrap_or(0); break }
            Err(e) => { eprintln!("{e}"); tokio::time::sleep(Duration::from_secs(20)).await }
        }
    }
    println!("listening as @{}", bot.name);
    if bot.group() != 0 && bot.state["edition"].as_str() != Some(&bot.edition()) {
        match bot.setup(bot.group()).await { Ok(s) => println!("group up to date: {s}"), Err(e) => eprintln!("group: {e}") }
    }
    tokio::select! { () = listen(&mut bot) => {}, () = stop() => {} }
}
async fn listen(bot: &mut Bot) {
    let mut next = 0;
    loop {
        let updates = match bot.call("getUpdates", json!({ "offset": next, "timeout": 50, "allowed_updates": ["message", "edited_message"] })).await {
            Ok(u) => u,
            Err(e) => { eprintln!("{e}"); tokio::time::sleep(Duration::from_secs(5)).await; continue }
        };
        for u in updates.as_array().into_iter().flatten() {
            next = u["update_id"].as_i64().unwrap_or(0) + 1;
            if u["message"].is_object() { bot.message(&u["message"], false).await } else if u["edited_message"].is_object() { bot.message(&u["edited_message"], true).await }
        }
    }
}
async fn stop() {
    #[cfg(unix)]
    if let Ok(mut term) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
        tokio::select! { _ = term.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
        return;
    }
    let _ = tokio::signal::ctrl_c().await;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn commands() {
        assert_eq!(parse("/bug", "FosfoBot"), Some(("bug".into(), "")));
        assert_eq!(parse("/News@fosfobot Version 1\nis out", "FosfoBot"), Some(("news".into(), "Version 1\nis out")));
        assert_eq!(parse("/bug@OtherBot", "FosfoBot"), None);
        assert_eq!(parse("hello /bug", "FosfoBot"), None);
    }
    #[test]
    fn spans() {
        assert_eq!((span("30m"), span("2h"), span("7d")), (Some(1800), Some(7200), Some(7 * DAY)));
        for bad in ["", "m", "0h", "-3h", "2x", "900d", "ñ"] { assert_eq!(span(bad), None, "{bad}") }
    }
    #[test]
    fn secrets() {
        for bad in ["see https://a.b/key=123/manifest.json", "http://tv.example/get.php?username=a&password=b", "magnet:?xt=urn", "https://x.y/list.m3u8", "stremio://a.b/manifest.json"] { assert!(has_secret(bad), "{bad}") }
        for good in ["how do I add an m3u list?", "what is manifest.json?", "https://fosfo.tv/privacy", "my username= does not work"] { assert!(!has_secret(good), "{good}") }
        assert!(has_secret(&words(&json!({ "text": "click here", "entities": [{ "type": "text_link", "url": "https://a.b/KEY/Manifest.json" }] }))));
    }
    #[test]
    fn texts_fit_telegram() {
        for t in TOPICS.iter().map(|t| t.intro).chain([WELCOME, FAQ, BUG, IDEA, TRANSLATE, PRIVACY, ADMIN]) {
            assert!(t.len() < 4096);
            for tag in ["b", "code", "i"] { assert_eq!(t.matches(&format!("<{tag}>")).count(), t.matches(&format!("</{tag}>")).count(), "{t}") }
        }
        assert!(MENU.iter().all(|(c, d)| c.len() <= 32 && d.len() <= 256));
        assert_eq!(escape("<b>&"), "&lt;b&gt;&amp;");
    }
}
