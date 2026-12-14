//! A small terminal viewer assembled entirely from Lumink's public APIs.

use std::{
    borrow::Cow,
    env,
    error::Error,
    ffi::{OsStr, OsString},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use lumink::go::Go;
use lumink::graphql::Graphql;
use lumink::lua::Lua;
use lumink::markdown::Markdown;
use lumink::php::Php;
use lumink::python::Python;
use lumink::rust::Rust;
use lumink::toml::Toml;
use lumink::typescript::{JavaScript, Json, Jsonc, Jsx, Tsx, TypeScript};
use lumink::yaml::Yaml;
use lumink::{EmbeddedHighlighter, Highlighter, Language, Mode, Theme, render_ansi};

use lumink_themes::THEMES;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const HELP: &str = "Usage: lumink-preview [OPTIONS] FILE

Highlight one UTF-8 source file as truecolor ANSI on stdout.

Options:
  -l, --language LANGUAGE   Override file extension detection
  -t, --theme ID_OR_FILE   Built-in ID or compiled .lumink file (default: github-dark-default)
      --semantic          Overlay semantic colors on syntax where supported
      --list-themes       List built-in theme IDs and display names
  -h, --help              Show this help

";

struct SourceLanguage {
    id: &'static str,
    extensions: &'static [&'static str],
    highlight: fn(&str, &Theme<'_>, Mode) -> Result<String>,
}

const LANGUAGES: &[SourceLanguage] = &[
    SourceLanguage {
        id: "go",
        extensions: &["go"],
        highlight: highlight::<Go>,
    },
    SourceLanguage {
        id: "graphql",
        extensions: &["graphql", "gql", "graphqls"],
        highlight: highlight::<Graphql>,
    },
    SourceLanguage {
        id: "lua",
        extensions: &["lua"],
        highlight: highlight::<Lua>,
    },
    SourceLanguage {
        id: "markdown",
        extensions: &["md", "markdown", "mdown", "mkd"],
        highlight: highlight_markdown,
    },
    SourceLanguage {
        id: "php",
        extensions: &["php", "phtml", "phpt"],
        highlight: highlight::<Php>,
    },
    SourceLanguage {
        id: "python",
        extensions: &["py", "pyi"],
        highlight: highlight::<Python>,
    },
    SourceLanguage {
        id: "rust",
        extensions: &["rs"],
        highlight: highlight::<Rust>,
    },
    SourceLanguage {
        id: "toml",
        extensions: &["toml"],
        highlight: highlight::<Toml>,
    },
    SourceLanguage {
        id: "yaml",
        extensions: &["yaml", "yml"],
        highlight: highlight::<Yaml>,
    },
    SourceLanguage {
        id: "typescript",
        extensions: &["ts", "mts", "cts"],
        highlight: highlight::<TypeScript>,
    },
    SourceLanguage {
        id: "typescriptreact",
        extensions: &["tsx"],
        highlight: highlight::<Tsx>,
    },
    SourceLanguage {
        id: "javascript",
        extensions: &["js", "mjs", "cjs"],
        highlight: highlight::<JavaScript>,
    },
    SourceLanguage {
        id: "javascriptreact",
        extensions: &["jsx"],
        highlight: highlight::<Jsx>,
    },
    SourceLanguage {
        id: "json",
        extensions: &["json"],
        highlight: highlight::<Json>,
    },
    SourceLanguage {
        id: "jsonc",
        extensions: &["jsonc"],
        highlight: highlight::<Jsonc>,
    },
];

impl SourceLanguage {
    fn named(name: &OsStr) -> Result<&'static Self> {
        LANGUAGES
            .iter()
            .find(|language| name == language.id)
            .ok_or_else(|| {
                format!("unknown language {name:?}; see --help for supported language IDs").into()
            })
    }

    fn for_path(path: &Path) -> Result<&'static Self> {
        let extension = path.extension().and_then(OsStr::to_str);
        LANGUAGES
            .iter()
            .find(|language| extension.is_some_and(|ext| language.extensions.contains(&ext)))
            .ok_or_else(|| {
                format!(
                    "cannot infer language for {}; use --language",
                    path.display()
                )
                .into()
            })
    }
}

fn highlight<L: Language + Default>(source: &str, theme: &Theme<'_>, mode: Mode) -> Result<String>
where
    L::Error: Error + 'static,
{
    let highlighted = Highlighter::with_mode(L::default(), theme, mode)?.highlight(source)?;
    Ok(render_ansi(highlighted.styled()))
}

fn highlight_markdown(source: &str, theme: &Theme<'_>, mode: Mode) -> Result<String> {
    let root = Highlighter::with_mode(Markdown, theme, mode)?;
    let mut highlighter = EmbeddedHighlighter::new(root);
    highlighter.register(Highlighter::with_mode(Yaml, theme, mode)?)?;
    highlighter.register(Highlighter::with_mode(TypeScript::default(), theme, mode)?)?;
    Ok(render_ansi(highlighter.highlight(source)?.styled()))
}

fn print_help(output: &mut impl Write) -> io::Result<()> {
    output.write_all(HELP.as_bytes())?;
    let languages = LANGUAGES
        .iter()
        .map(|language| language.id)
        .collect::<Vec<_>>();
    writeln!(output, "Languages: {}", languages.join(", "))
}

fn theme_bytes(name: &OsStr) -> Result<Cow<'static, [u8]>> {
    if let Some(bytes) = name
        .to_str()
        .and_then(|id| THEMES.iter().find(|theme| theme.id() == id))
    {
        return Ok(Cow::Borrowed(bytes.bytes()));
    }
    let path = Path::new(name);
    fs::read(path).map(Cow::Owned).map_err(|error| {
        format!(
            "cannot load theme {}: {error}; use --list-themes for built-in IDs",
            path.display()
        )
        .into()
    })
}

fn run() -> Result<()> {
    let mut args = env::args_os().skip(1).peekable();
    let mut output = io::stdout().lock();
    if args.peek().is_none() {
        return Ok(print_help(&mut output)?);
    }
    let mut file = None;
    let mut language = None;
    let mut mode = Mode::default();
    let mut theme = OsString::from("github-dark-default");
    while let Some(argument) = args.next() {
        match argument.to_str() {
            Some("-h" | "--help") => {
                return Ok(print_help(&mut output)?);
            }
            Some("--semantic") => mode = Mode::Combined,
            Some("--list-themes") => {
                let mut themes = THEMES.iter().collect::<Vec<_>>();
                themes.sort_by_key(|theme| theme.id());
                for theme in themes {
                    writeln!(output, "{}\t{}", theme.id(), theme.name)?;
                }
                return Ok(());
            }
            Some("-l" | "--language") => {
                language = Some(SourceLanguage::named(
                    &args.next().ok_or("--language needs a language ID")?,
                )?);
            }
            Some("-t" | "--theme") => {
                theme = args.next().ok_or("--theme needs a theme ID or file")?
            }
            Some("--") => {
                for path in args.by_ref() {
                    if file.replace(PathBuf::from(path)).is_some() {
                        return Err("expected one source file".into());
                    }
                }
            }
            Some(value) if value.starts_with('-') => {
                return Err(format!("unknown option {value}; use --help").into());
            }
            _ => {
                if file.replace(PathBuf::from(argument)).is_some() {
                    return Err("expected one source file".into());
                }
            }
        }
    }
    let file = file.ok_or("expected a source file; use --help")?;
    let language = match language {
        Some(language) => language,
        None => SourceLanguage::for_path(&file)?,
    };
    let source =
        fs::read_to_string(&file).map_err(|error| format!("{}: {error}", file.display()))?;
    let bytes = theme_bytes(&theme)?;
    let theme = Theme::from_bytes(&bytes)?;
    output.write_all((language.highlight)(&source, &theme, mode)?.as_bytes())?;
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error)
            if error
                .downcast_ref::<io::Error>()
                .is_some_and(|error| error.kind() == io::ErrorKind::BrokenPipe) =>
        {
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("lumink-preview: {error}");
            ExitCode::FAILURE
        }
    }
}
