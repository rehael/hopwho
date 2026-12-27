//! The settings file: `config.toml` in the user's settings folder. It is written with
//! comments on the first start and only read after that.

use crate::theme::Theme;
use hopwho_core::dns::Resolver;
use std::path::PathBuf;

pub struct Config {
    pub theme: Theme,
    pub resolver: Resolver,
    /// What is wrong with the file, in words for the status line. The rest of it still counts.
    pub problems: Vec<String>,
}

/// `%APPDATA%\hopwho\config.toml`, or the XDG and macOS equivalents.
pub fn path() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let folder = if cfg!(windows) {
        var("APPDATA")?
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support")
    } else {
        var("XDG_CONFIG_HOME").or_else(|| Some(var("HOME")?.join(".config")))?
    };
    Some(folder.join(hopwho_core::NAME).join("config.toml"))
}

/// Reads the settings; writes the commented file first when there is none.
pub fn load() -> Config {
    let Some(path) = path() else {
        return parse("");
    };
    match std::fs::read_to_string(&path) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut config = parse("");
            let written = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&path, template()));
            if let Err(e) = written {
                config
                    .problems
                    .push(format!("{} could not be written: {e}", path.display()));
            }
            config
        }
        Err(e) => {
            let mut config = parse("");
            config
                .problems
                .push(format!("{} could not be read: {e}", path.display()));
            config
        }
    }
}

fn parse(text: &str) -> Config {
    let mut config = Config {
        theme: Theme::dark(),
        resolver: Resolver::System,
        problems: Vec::new(),
    };
    let table = match text.parse::<toml::Table>() {
        Ok(table) => table,
        Err(e) => {
            let first = e.to_string().lines().next().unwrap_or_default().to_owned();
            config.problems.push(format!("config.toml: {first}"));
            return config;
        }
    };
    if let Some(theme) = table.get("theme").and_then(toml::Value::as_table) {
        match theme
            .get("preset")
            .map(|v| v.as_str().and_then(Theme::preset))
        {
            Some(Some(preset)) => config.theme = preset,
            Some(None) => config
                .problems
                .push("config.toml: theme.preset is \"dark\" or \"light\"".into()),
            None => {}
        }
        for (name, value) in theme.iter().filter(|(name, _)| *name != "preset") {
            let set = value
                .as_str()
                .ok_or_else(|| format!("`{name}` takes a colour in quotes"))
                .and_then(|value| config.theme.set(name, value));
            if let Err(problem) = set {
                config
                    .problems
                    .push(format!("config.toml: theme: {problem}"));
            }
        }
    }
    if let Some(resolver) = table
        .get("lookup")
        .and_then(|lookup| lookup.get("resolver"))
    {
        match resolver.as_str().and_then(Resolver::from_key) {
            Some(resolver) => config.resolver = resolver,
            None => config.problems.push(format!(
                "config.toml: lookup.resolver is one of {}",
                keys().join(", ")
            )),
        }
    }
    config
}

fn keys() -> Vec<String> {
    Resolver::all()
        .iter()
        .map(|r| r.key().to_lowercase())
        .collect()
}

/// The file as it is written on the first start: every setting, commented out where the
/// default applies anyway.
fn template() -> String {
    let mut out = String::from(
        "# hopwho settings. The file is read when the window starts.\n\
         \n\
         [lookup]\n\
         # Who answers DNS questions when the window opens. The window can switch at any time.\n",
    );
    out.push_str(&format!("# One of: {}\n", keys().join(", ")));
    out.push_str(
        "resolver = \"system\"\n\
         \n\
         [theme]\n\
         # \"dark\" or \"light\". The button in the window switches for one session.\n\
         preset = \"dark\"\n\
         \n\
         # Single colours of the preset can be replaced. These are the values of both presets;\n\
         # remove the `#` in front of a line to change that colour.\n",
    );
    let light = Theme::light().colors();
    for ((name, dark), (_, light)) in Theme::dark().colors().into_iter().zip(light) {
        let line = format!("# {name} = \"{dark}\"");
        out.push_str(&format!("{line:<28}# light: {light}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_template_is_the_defaults() {
        let template = template();
        let config = parse(&template);
        assert_eq!(config.problems, Vec::<String>::new());
        assert_eq!(config.theme, Theme::dark());
        assert_eq!(config.resolver, Resolver::System);
        // Every colour line works once its `#` is removed.
        let open: String = template
            .lines()
            .map(|line| match line.strip_prefix("# ") {
                Some(rest) if rest.contains(" = \"#") => rest,
                _ => line,
            })
            .collect::<Vec<_>>()
            .join("\n");
        let config = parse(&open);
        assert_eq!(config.problems, Vec::<String>::new());
        assert_eq!(config.theme, Theme::dark());
    }

    #[test]
    fn settings_are_read() {
        let config = parse(
            "[lookup]\nresolver = \"Cloudflare\"\n[theme]\npreset = \"light\"\naccent = \"#000000\"\n",
        );
        assert_eq!(config.problems, Vec::<String>::new());
        assert_eq!(config.resolver, Resolver::CLOUDFLARE);
        assert!(!config.theme.dark);
        assert_eq!(config.theme.colors()[9], ("accent", "#000000".to_owned()));
    }

    #[test]
    fn mistakes_are_named_and_the_rest_counts() {
        let config = parse(
            "[lookup]\nresolver = \"quad9\"\n[theme]\npreset = \"light\"\nacent = \"#000\"\nline = 5\n",
        );
        assert_eq!(config.problems.len(), 3, "{:?}", config.problems);
        assert!(!config.theme.dark);
        assert_eq!(parse("[theme").problems.len(), 1);
    }
}
