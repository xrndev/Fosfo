//! Emails with the codes, in the app's language.
use lettre::message::{Mailbox, MultiPart};
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

pub enum Mail {
    Smtp(Box<AsyncSmtpTransport<Tokio1Executor>>, Mailbox),
    Console,
    #[cfg(test)]
    Kept(std::sync::Mutex<Vec<(String, String)>>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind { Confirm, Reset, /** Someone is trying to create an account with an email that already has one. */ Exists, /** The Plus trial is ending; the value is the days left. */ Trial, /** Invitation to a family; the value is who invites. */ Invite, /** A yearly plan renews; the value is "plan|date|price". */ Renewal }

/// These three are always in English. Text and the same letter with buttons.
fn letter(kind: Kind, data: &str) -> Option<(String, String, String)> {
    let web = crate::web();
    let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let page = |inside: String| format!("<!doctype html><html lang=\"en\"><body style=\"margin:0;background:#04100a;color:#e8f6ec;font:17px/1.5 system-ui,sans-serif\"><div style=\"max-width:560px;margin:auto;padding:36px 22px\"><p style=\"font-size:26px;font-weight:700;color:#93f5b5;margin:0 0 24px\">{}</p>{inside}</div></body></html>", name());
    let button = |to: &str, text: &str, main: bool| format!("<a href=\"{web}/account#{to}\" style=\"display:block;margin:0 0 10px;padding:14px 18px;border-radius:12px;text-decoration:none;font-weight:700;{}\">{text}</a>", if main { "background:#93f5b5;color:#052013" } else { "border:1px solid #6fae87;color:#e8f6ec" });
    Some(match kind {
        Kind::Trial => {
            let left = if data == "1" { "1 day".into() } else { format!("{data} days") };
            let intro = format!("Your free trial of {} Plus ends in {left}.", name());
            let after = format!("You do not have to do anything. We never asked for a card, so you will not be charged. When the trial ends, {} keeps working with your main profile and keeps syncing your first 2 devices. Nothing is deleted.", name());
            let options = [("plus_year", "Plus, 24 € a year, for 2 people"), ("plus_month", "Plus, 2.99 € a month, for 2 people"), ("family_year", "Family, 39 € a year, up to 5 people"), ("family_month", "Family, 4.99 € a month, up to 5 people")];
            let list: String = options.iter().map(|(k, t)| format!("- {t}: {web}/account#buy-{k}\n")).collect();
            let buttons: String = options.iter().enumerate().map(|(i, (k, t))| button(&format!("buy-{k}"), t, i == 0)).collect();
            (format!("Your Lumbra Plus trial ends in {left}").replace("Lumbra", name()),
                format!("{intro}\n\nTo keep all your profiles and devices and watching together from afar, choose a plan:\n\n{list}\nPrices include VAT. Plans renew until you cancel, which you can do at any time from your account.\n\n{after}\n\nYou get this message once because you have an account at {web}.\n"),
                page(format!("<h1 style=\"font-size:24px;line-height:1.25;margin:0 0 16px\">{intro}</h1><p>To keep all your profiles and devices and watching together from afar, choose a plan:</p>{buttons}<p style=\"color:#b9d2c3;font-size:15px\">Prices include VAT. Plans renew until you cancel, which you can do at any time from your account.</p><p>{after}</p><p style=\"color:#a9c5b4;font-size:14px\">You get this message once because you have an account at {web}.</p>")))
        }
        Kind::Invite => {
            let what = format!("invited you to their {} plan. It is free for you: all your devices in sync and watching together from afar. Nobody sees your library.", name());
            (format!("You are invited to a {} plan", name()),
                format!("{data} {what}\n\nSign in or create an account with this email address, and accept the invitation: {web}/account#plans\n\nIf you do not know this person, ignore this message.\n"),
                page(format!("<h1 style=\"font-size:24px;line-height:1.25;margin:0 0 16px\">You are invited</h1><p>{} {what}</p><p>Sign in or create an account with this email address, and accept the invitation:</p>{}<p style=\"color:#a9c5b4;font-size:14px\">If you do not know this person, ignore this message.</p>", safe(data), button("plans", "See the invitation", true))))
        }
        Kind::Renewal => {
            let mut parts = data.splitn(3, '|');
            let (plan, date, price) = (parts.next()?, parts.next()?, parts.next()?);
            let title = format!("Your {} {plan} plan renews on {date}", name());
            let what = format!("If you do nothing, it will renew for another year and you will be charged {price}, VAT included.");
            let stop = format!("If you do not want to go on, cancel before {date}. You will not be charged, your plan stays on until that day, and nothing is deleted.");
            (title.clone(),
                format!("{title}.\n\n{what}\n\n{stop}\n\nManage or cancel your plan: {web}/account#plans\n\nYou can also write to hello@fosfo.tv or see the terms of sale: {web}/terms\n"),
                page(format!("<h1 style=\"font-size:24px;line-height:1.25;margin:0 0 16px\">{title}</h1><p>{what}</p><p>{stop}</p>{}<p style=\"color:#a9c5b4;font-size:14px\">You can also write to hello@fosfo.tv or see the <a href=\"{web}/terms\" style=\"color:#93f5b5\">terms of sale</a>.</p>", button("plans", "Manage or cancel your plan", true))))
        }
        _ => return None,
    })
}

fn text(kind: Kind, lang: &str, code: &str) -> (String, String) {
    let (subject, before, after) = match (kind, lang) {
        (Kind::Exists, l) if l.starts_with("es") => ("Ya tienes cuenta en Lumbra", "Alguien ha intentado crear una cuenta de Lumbra con este correo, pero ya tienes una. Entra con tu contraseña o pulsa \"He olvidado la contraseña\".", ""),
        (Kind::Exists, "pt") => ("Já tem conta no Lumbra", "Alguém tentou criar uma conta do Lumbra com este e-mail, mas já existe uma. Entre com a sua senha ou recupere-a.", ""),
        (Kind::Exists, "fr") => ("Vous avez déjà un compte Lumbra", "Quelqu'un a essayé de créer un compte Lumbra avec cette adresse, mais vous en avez déjà un. Connectez-vous ou réinitialisez votre mot de passe.", ""),
        (Kind::Exists, "it") => ("Hai già un account Lumbra", "Qualcuno ha provato a creare un account Lumbra con questo indirizzo, ma ne hai già uno. Accedi o recupera la password.", ""),
        (Kind::Exists, "de") => ("Du hast bereits ein Lumbra-Konto", "Jemand wollte mit dieser Adresse ein Lumbra-Konto erstellen, du hast aber schon eines. Melde dich an oder setze dein Passwort zurück.", ""),
        (Kind::Exists, _) => ("You already have a Lumbra account", "Someone tried to create a Lumbra account with this address, but you already have one. Sign in or reset your password.", ""),
        (_, l) if l.starts_with("es") => ("Tu código de Lumbra", "Tu código de Lumbra es:", "Caduca en 15 minutos. Si no lo has pedido tú, ignora este correo."),
        (_, "pt") => ("O seu código do Lumbra", "O seu código do Lumbra é:", "Expira em 15 minutos. Se não o pediu, ignore este e-mail."),
        (_, "fr") => ("Votre code Lumbra", "Votre code Lumbra est :", "Il expire dans 15 minutes. Si vous ne l'avez pas demandé, ignorez cet e-mail."),
        (_, "it") => ("Il tuo codice Lumbra", "Il tuo codice Lumbra è:", "Scade tra 15 minuti. Se non l'hai chiesto tu, ignora questa email."),
        (_, "de") => ("Dein Lumbra-Code", "Dein Lumbra-Code lautet:", "Er läuft in 15 Minuten ab. Wenn du ihn nicht angefordert hast, ignoriere diese E-Mail."),
        _ => ("Your Lumbra code", "Your Lumbra code is:", "It expires in 15 minutes. If you did not ask for it, ignore this email."),
    };
    let named = |t: &str| t.replace("Lumbra", name());
    (named(subject), if kind == Kind::Exists { named(before) } else { format!("{}\n\n    {code}\n\n{after}\n", named(before)) })
}
/// Name of the app in the emails: `LUMBRA_NOMBRE`, or Fosfo.
fn name() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| std::env::var("LUMBRA_NOMBRE").ok().filter(|n| !n.is_empty()).unwrap_or_else(|| "Fosfo".into()))
}

#[test]
fn mails_carry_the_brand() {
    for lang in ["es", "pt", "fr", "it", "de", "en"] {
        for kind in [Kind::Confirm, Kind::Reset, Kind::Exists] {
            let (subject, body) = text(kind, lang, "123456");
            assert!(subject.contains("Fosfo") && !format!("{subject}{body}").contains("Lumbra"), "{lang} {kind:?}");
            assert_eq!(body.contains("123456"), kind != Kind::Exists);
        }
    }
}

impl Mail {
    pub fn new(url: &str, from: &str) -> Result<Self, String> {
        if url == "consola" { return Ok(Self::Console) }
        if !url.starts_with("smtps://") && !url.contains("tls=required") { return Err("LUMBRA_SMTP has to be encrypted (smtps://)".into()) }
        // The error could repeat the address, which contains the key.
        let smtp = AsyncSmtpTransport::<Tokio1Executor>::from_url(url).map_err(|_| "LUMBRA_SMTP is not valid")?.build();
        Ok(Self::Smtp(Box::new(smtp), from.parse().map_err(|_| "LUMBRA_REMITE is not valid")?))
    }
    /// Sends it without making anyone wait: if the time differed, it would reveal which emails have an account. Says whether it went out.
    pub async fn send(&self, to: &str, kind: Kind, lang: &str, code: &str) -> bool {
        let long = letter(kind, code);
        let (subject, body) = match &long { Some((s, b, _)) => (s.clone(), b.clone()), None => text(kind, lang, code) };
        match self {
            Self::Smtp(smtp, from) => {
                let Ok(to) = to.parse::<Mailbox>() else { return false };
                let m = Message::builder().from(from.clone()).to(to).subject(subject);
                let Ok(m) = (match long { Some((_, plain, html)) => m.multipart(MultiPart::alternative_plain_html(plain, html)), None => m.body(body) }) else { return false };
                if let Err(e) = smtp.send(m).await { eprintln!("mail: {e}"); return false }
            }
            Self::Console => println!("[{to}] {subject}: {code}"),
            #[cfg(test)]
            Self::Kept(all) => all.lock().unwrap().push((to.into(), match kind { Kind::Exists => "existe".into(), Kind::Trial | Kind::Invite | Kind::Renewal => body, _ => code.into() })),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn letters_offer_every_plan_and_escape_names() {
        let (subject, plain, html) = letter(Kind::Trial, "1").unwrap();
        assert!(subject.ends_with("ends in 1 day"), "{subject}");
        for k in ["plus_year", "plus_month", "family_year", "family_month"] { assert!(plain.contains(&format!("#buy-{k}\n")) && html.contains(&format!("#buy-{k}\""))) }
        if let Ok(f) = std::env::var("CARTA") { std::fs::write(f, html).unwrap() }
        let (_, _, html) = letter(Kind::Invite, "<b>@x.es").unwrap();
        assert!(html.contains("&lt;b&gt;@x.es") && !html.contains("<b>@"));
        let (_, plain, html) = letter(Kind::Renewal, "Plus|5 January 2028|24 €").unwrap();
        for k in ["renews on 5 January 2028", "charged 24 €", "cancel before 5 January 2028", "account#plans"] { assert!(plain.contains(k) && html.contains(k), "{k}") }
        if let Ok(f) = std::env::var("CARTA") { std::fs::write(f + ".2.html", html).unwrap() }
        assert!(letter(Kind::Confirm, "1").is_none());
    }
}
