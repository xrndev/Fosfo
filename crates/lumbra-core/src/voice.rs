//! Tells Castilian and Latin American apart by what is said: transcribes a stretch of audio and looks for forms typical of each variant.
use crate::lang::Lang;
use crate::{Error, Result, download};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Engine and model, downloaded separately. The hash prevents running anything else.
const ENGINE: (&str, &str) = ("https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-x64.zip", "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b");
const MODEL: (&str, &str) = ("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin", "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb");
/// Size of the two downloads.
pub const SIZE: u64 = 199_253_915;

fn engine(dir: &Path) -> PathBuf { dir.join("engine").join("Release").join("whisper-cli.exe") }
fn model(dir: &Path) -> PathBuf { dir.join("model.bin") }
pub fn installed(dir: &Path) -> bool { engine(dir).is_file() && model(dir).is_file() }

pub async fn install(client: &reqwest::Client, dir: &Path, progress: impl Fn(u64)) -> Result<()> {
    let io = |e: std::io::Error| Error::Storage(e.to_string());
    let out = dir.join("engine");
    tokio::fs::create_dir_all(&out).await.map_err(io)?;
    let zip = dir.join("engine.zip");
    download::file(client, ENGINE.0, ENGINE.1, &zip, &progress).await?;
    // Windows' tar also opens ZIP.
    let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32").join("tar.exe");
    let done = quiet(&tar).arg("-xf").arg(&zip).arg("-C").arg(&out).status().await.map_err(io)?;
    let base = tokio::fs::metadata(&zip).await.map_or(0, |m| m.len());
    let _ = tokio::fs::remove_file(&zip).await;
    if !done.success() || !engine(dir).is_file() { return Err(Error::Data("the voice engine could not be opened".into())) }
    download::file(client, MODEL.0, MODEL.1, &model(dir), |n| progress(base + n)).await
}

/// Process without a window and with low priority, so as not to hinder the video.
fn quiet(exe: &Path) -> tokio::process::Command {
    let mut c = tokio::process::Command::new(exe);
    c.stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    c.creation_flags(0x0800_0000 | 0x4000);
    c
}

/// Text of a WAV in Spanish.
pub async fn transcribe(dir: &Path, wav: &Path) -> Result<String> {
    let mut c = quiet(&engine(dir));
    c.arg("-m").arg(model(dir)).arg("-f").arg(wav).args(["-l", "es", "-nt", "-np", "-t", "4"]);
    let out = tokio::time::timeout(Duration::from_secs(600), c.output()).await.map_err(|_| Error::Timeout)?.map_err(|e| Error::Storage(e.to_string()))?;
    if !out.status.success() { return Err(Error::Data("the voice engine failed".into())) }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Variant according to the vocabulary. It requires several pieces of evidence that do not contradict each other.
pub fn classify(text: &str) -> Option<Lang> {
    let (mut spain, mut america) = (0, 0);
    for w in text.to_lowercase().split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()) {
        let points = match w {
            "vosotros" | "vosotras" | "os" | "vuestro" | "vuestra" | "vuestros" | "vuestras" | "sois" | "gilipollas" => 3,
            "ordenador" | "móvil" | "coger" | "coge" | "cojo" | "cogido" | "mola" | "hostia" | "joder" | "zumo" => 2,
            "vale" | "tío" | "tía" | "coche" | "gafas" | "enfadado" | "enfadada" => 1,
            "ahorita" | "platicar" | "celular" | "güey" | "wey" | "órale" | "pendejo" | "tenés" | "querés" | "podés" => -3,
            "ustedes" | "computadora" | "carro" | "enojado" | "enojada" | "enojes" | "rentar" => -2,
            "manejar" | "jugo" | "lentes" | "boleto" | "acá" => -1,
            // "habéis", "queráis": they only exist with vosotros. Nouns in -éis are plurals of -ey or numbers.
            w if w.chars().count() > 4 && (w.ends_with("áis") || w.ends_with("éis")) && !w.ends_with("séis") => 3,
            _ => 0,
        };
        if points > 0 { spain += points } else { america -= points }
    }
    if spain >= 5 && spain >= america * 3 { Some(Lang::Castellano) } else if america >= 5 && america >= spain * 3 { Some(Lang::Latino) } else { None }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vocabulary() {
        assert_eq!(classify("¿Qué hacéis aquí? Os he dicho que no podéis entrar. ¡Vale, tío!"), Some(Lang::Castellano));
        assert_eq!(classify("Ustedes no pueden entrar. ¿Trajeron el carro? Ahorita vengo."), Some(Lang::Latino));
        // In Spain usted is also used; "vosotros" and "os" are the good evidence.
        assert_eq!(classify("Ustedes dirán."), None);
        assert_eq!(classify("Ustedes esperen. Vosotros, venid; os quiero ver."), Some(Lang::Castellano));
        assert_eq!(classify("Ustedes, el carro. ¡Os espero!"), None);
        assert_eq!(classify("Buenos días. Son las dieciséis horas."), None);
    }
}
