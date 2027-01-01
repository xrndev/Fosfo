//! Everything the bot says. HTML as Telegram accepts it: b, i, a, code.

/// `icon`: one of the emojis Telegram allows as a topic picture (getForumTopicIconStickers).
pub struct Topic { pub key: &'static str, pub icon: &'static str, pub name: &'static str, pub color: u32, pub closed: bool, pub intro: &'static str }

/// The sections of the group, in the order they are created. `closed`: only admins write there.
pub const TOPICS: [Topic; 7] = [
    Topic { key: "news", icon: "📣", name: "News", color: 9367192, closed: true, intro: "<b>News</b>\nNew versions and announcements. Only admins post here, so you can keep this one on and mute the rest.\n\nUse /download to see if there is a version for your device." },
    Topic { key: "rules", icon: "📝", name: "Rules and FAQ", color: 16766590, closed: true, intro: RULES },
    Topic { key: "help", icon: "❓", name: "Help", color: 7322096, closed: false, intro: "<b>Help</b>\nQuestions about installing or using Fosfo. Please include:\n\n• Your device and its system version\n• Your Fosfo version, in Settings\n• What you did and what happened\n\nTry /faq first, and /status if accounts or the website fail. Hide addresses, keys and emails in your screenshots." },
    Topic { key: "bugs", icon: "❗", name: "Bugs", color: 16478047, closed: false, intro: "<b>Bugs</b>\nSomething broken? Post it here:\n\n1. Look for it in this topic first. If it is there, add your device as a reply.\n2. Send /bug to get a form to copy.\n3. One message per bug, with a screenshot if you can.\n\nHide addresses, keys and emails in your screenshots." },
    Topic { key: "ideas", icon: "💡", name: "Ideas", color: 16749490, closed: false, intro: "<b>Ideas</b>\nWhat would make Fosfo better? Say what you want to do and what stops you today. React with 👍 to the ideas you like.\n\nSend /idea to get a form to copy." },
    Topic { key: "translations", icon: "🗣", name: "Translations", color: 13338331, closed: false, intro: "<b>Translations</b>\nFosfo has 14 interface languages, and most have not been checked by a native speaker. If a text sounds wrong, post the language, the current text and your version. No code needed.\n\nSend /translate to get a form to copy." },
    Topic { key: "development", icon: "💻", name: "Development", color: 7322096, closed: false, intro: "<b>Development</b>\nFosfo is written in Rust, with Slint and libmpv, under the GPL-3.0. Talk here before starting a big change." },
];

/// Pinned in General: the first thing a new person sees.
pub const WELCOME: &str = "<b>Welcome to the Fosfo community 👋</b>\n\n\
Fosfo is a fast, native and open source video player for TV, phone and computer. It has no ads and comes with no films or channels: it plays what you connect to it.\n\n\
<b>Start here</b>\n\
🌐 Website and demo: fosfo.tv\n\
💻 Code: {github}\n\
📝 Rules: /rules\n\
❓ Common questions: /faq\n\n\
{topics}\n\n\
Send /help to see everything the bot can do.";

pub const RULES: &str = "<b>Rules</b>\n\
1. Be kind. No insults, harassment or discrimination.\n\
2. <b>Fosfo is a player. It comes with no films, series or channels, and nobody here will help you find them.</b> Do not ask for or share pirated content, or add-ons, lists or services that give access to it.\n\
3. Never post add-on addresses, lists or keys. They often contain your private account key. The bot deletes the ones it recognises.\n\
4. Write in English and use the right topic.\n\
5. No ads, spam or invite links.\n\
6. Admins never message you first, and never ask for passwords, codes or money.\n\n\
Copyright claims: legal@fosfo.tv";

pub const FAQ: &str = "<b>Frequently asked questions</b>\n\n\
<b>What is Fosfo?</b>\nA fast, native video player for TV, phone and computer. Free, open source and without ads.\n\n\
<b>Does it come with films or channels?</b>\nNo. It plays what you connect to it: your own files, free content or anything you have permission to watch.\n\n\
<b>Can you recommend me add-ons or lists?</b>\nOnly the few the app itself suggests, in Add-ons. Please do not ask for others here.\n\n\
<b>Do I need an account?</b>\nYes, a free one. Create it on our website and sign in once on each device.\n\n\
<b>Why is it not in the app stores?</b>\nIt is installed from our website. On Android and TV you have to allow installs from your browser.\n\n\
<b>Something does not work. What now?</b>\nSend /bug and fill in the form.";

pub const BUG: &str = "<b>Copy this form, fill it in and post it in Bugs</b>\n\n\
<code>Device and system:\nFosfo version:\nWhat I did:\nWhat I expected:\nWhat happened:\nDoes it always happen?:</code>\n\n\
A screenshot helps. Hide addresses, keys and emails first.";

pub const IDEA: &str = "<b>Copy this form, fill it in and post it in Ideas</b>\n\n\
<code>What I want to do:\nWhat stops me today:\nHow it could work:\nDevice:</code>";

pub const TRANSLATE: &str = "<b>Fix a translation</b>\n\nPost this in Translations:\n\n\
<code>Language:\nWhere it appears:\nCurrent text:\nBetter text:</code>";

pub const PRIVACY: &str = "<b>What this bot keeps</b>\n\
The time you joined, for one day, so it can stop spam links, and how many warnings you have. It reads messages to find private keys and spam, and does not store them.\n\nTo have your data deleted, write to hello@fosfo.tv. The rest is at fosfo.tv/privacy.";

pub const ADMIN: &str = "<b>Admin commands</b>\n\
/setup · create the missing topics, their pinned messages and the menu\n\
/news text · post in News and pin it\n\n\
As a reply to someone's message:\n\
/warn reason · third warning mutes for a day\n\
/mute 2h · also 30m or 7d\n\
/unmute\n\
/ban\n\
/del · delete the message";

/// Commands of the menu, with their description.
pub const MENU: [(&str, &str); 11] = [
    ("help", "What this bot can do"), ("topics", "Where to post what"), ("rules", "Group rules"), ("faq", "Frequently asked questions"),
    ("download", "Get Fosfo"), ("bug", "Report a bug"), ("idea", "Suggest something"), ("translate", "Fix a translation"),
    ("status", "Are the website and accounts working?"), ("donate", "Support the project"), ("privacy", "What this bot keeps"),
];
