use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::{env, fs};

/// The brand being built: identifier and name. Without `LUMBRA_BRAND` it is Fosfo; `lumbra` is the common one and the rest come from `brands/<identifier>`.
struct Brand { id: String, name: String, dir: Option<PathBuf> }
impl Brand {
    fn chosen() -> Self {
        println!("cargo:rerun-if-env-changed=LUMBRA_BRAND");
        let id = env::var("LUMBRA_BRAND").ok().filter(|i| !i.is_empty()).unwrap_or_else(|| "fosfo".into());
        if id == "lumbra" { return Self { id: "lumbra".into(), name: "Lumbra".into(), dir: None } }
        assert!(id.bytes().all(|b| b.is_ascii_lowercase()), "LUMBRA_BRAND only takes lower-case letters");
        let dir = Path::new("../../brands").join(&id);
        println!("cargo:rerun-if-changed={}", dir.display());
        let name = fs::read_to_string(dir.join("name.txt")).expect("brands/<brand>/name.txt is missing").trim().to_string();
        Self { id, name, dir: Some(dir) }
    }
    /// The name is also declined in some languages.
    fn rename(&self, text: &str) -> String {
        if self.dir.is_none() { return text.into() }
        ["Lumbrę", "Lumbry", "Lumbrą", "Lumbrze", "Lumbra"].iter().fold(text.to_string(), |t, n| t.replace(n, &self.name))
    }
    /// A resource of the brand or, if it does not have it, the common one.
    fn asset(&self, name: &str) -> PathBuf {
        self.dir.as_ref().map(|d| d.join("assets").join(name)).filter(|p| p.exists()).unwrap_or_else(|| Path::new("assets").join(name))
    }
    /// Screens to build: the common ones with the brand's on top.
    fn screens(&self, out: &Path) -> PathBuf {
        let Some(dir) = &self.dir else { return "ui".into() };
        let to = out.join("brand");
        let _ = fs::remove_dir_all(&to);
        fs::create_dir_all(to.join("assets")).expect("brand");
        fs::create_dir_all(to.join("ui")).expect("brand");
        fs::copy(self.asset("icon.svg"), to.join("assets/icon.svg")).expect("icon");
        fs::create_dir_all(to.join("assets/avatars")).expect("avatars");
        for f in fs::read_dir("assets/avatars").expect("avatars").flatten() { fs::copy(f.path(), to.join("assets/avatars").join(f.file_name())).expect("avatars"); }
        for from in [PathBuf::from("ui"), dir.join("ui")] {
            for f in fs::read_dir(from).expect("ui").flatten() {
                let (path, to) = (f.path(), to.join("ui").join(f.file_name()));
                if path.extension().is_some_and(|e| e == "slint") { fs::write(to, self.rename(&fs::read_to_string(path).expect("slint"))).expect("slint") } else { fs::copy(path, to).expect("asset"); }
            }
        }
        to.join("ui")
    }
}

/// Turns `translations/texts.txt` into the files Slint understands. Fails if any text is missing.
fn translations(brand: &Brand, ui: &Path, out: &Path) {
    let table = brand.rename(&fs::read_to_string("translations/texts.txt").expect("translations/texts.txt is missing"));
    let mut rows = table.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).map(|l| l.split('|').map(str::trim).collect::<Vec<_>>());
    let head = rows.next().expect("empty table");
    let rows: Vec<_> = rows.collect();
    for r in &rows {
        assert!(r.len() == head.len() && r.iter().all(|c| !c.is_empty()), "texts.txt: wrong columns in \"{}\"", r[0]);
        assert!(r.iter().all(|c| *c == "=" || c.contains("{}") == r[0].contains("{}")), "texts.txt: {{}} is missing in \"{}\"", r[0]);
    }
    let known: BTreeSet<&str> = rows.iter().map(|r| r[0]).collect();
    for f in fs::read_dir(ui).expect("ui").flatten().filter(|f| f.path().extension().is_some_and(|e| e == "slint")) {
        let code = fs::read_to_string(f.path()).expect("slint");
        for part in code.split("@tr(\"").skip(1) {
            // "text" or "context" => "text", as in the table.
            let mut p = part.split('"');
            let (first, link, second) = (p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().unwrap_or(""));
            let text = if link.trim() == "=>" { format!("{first} => {second}") } else { first.to_string() };
            assert!(known.contains(text.as_str()), "not translated into {}: \"{text}\"", f.path().display());
        }
    }
    let spain = head.iter().position(|l| *l == "es").expect("the es column is missing");
    let q = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    for (i, lang) in head.iter().enumerate().skip(1) {
        let mut po = String::from("msgid \"\"\nmsgstr \"\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\"Content-Transfer-Encoding: 8bit\\n\"\n");
        for r in &rows {
            let (context, text) = r[0].split_once(" => ").map_or((None, r[0]), |(c, t)| (Some(c), t));
            // Latin American Spanish starts from the one from Spain, not from English.
            let or = |c: usize, same| if r[c] == "=" { same } else { r[c] };
            let value = or(i, if *lang == "es_419" { or(spain, text) } else { text });
            if let Some(c) = context { po += &format!("\nmsgctxt \"{}\"", q(c)); }
            po += &format!("\nmsgid \"{}\"\nmsgstr \"{}\"\n", q(text), q(value));
        }
        let dir = out.join(lang).join("LC_MESSAGES");
        fs::create_dir_all(&dir).expect("translations");
        fs::write(dir.join("lumbra-desktop.po"), po).expect("translations");
    }
}

fn main() {
    let (brand, out) = (Brand::chosen(), PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR")));
    println!("cargo:rustc-env=BRAND_NAME={}", brand.name);
    println!("cargo:rustc-env=BRAND_ID={}", brand.id);
    let ui = brand.screens(&out);
    let out = out.join("translations");
    translations(&brand, &ui, &out);
    let config = slint_build::CompilerConfiguration::new()
        .with_style("fluent-dark".into())
        .with_default_translation_context(slint_build::DefaultTranslationContext::None)
        .with_bundled_translations(out);
    slint_build::compile_with_config(ui.join("app.slint"), config).expect("error building the interface");
    // There are no Windows resources when building for Android from Windows.
    #[cfg(windows)]
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|o| o == "windows") {
        println!("cargo:rerun-if-changed=assets/icon.ico");
        winresource::WindowsResource::new().set_icon(&brand.asset("icon.ico").to_string_lossy()).set("ProductName", &brand.name).set("FileDescription", &brand.name).compile().expect("icon");
    }
    println!("cargo:rerun-if-changed=translations");
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed=assets/avatars");
}
