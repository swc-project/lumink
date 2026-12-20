//! A small terminal viewer assembled entirely from Lumink's public APIs.

mod languages;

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

use languages::SourceLanguage;
use lumink::{Mode, Theme};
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

fn print_help(output: &mut impl Write) -> io::Result<()> {
    output.write_all(HELP.as_bytes())?;
    let languages = languages::names().collect::<Vec<_>>();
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
    output.write_all(language.highlight(&source, &theme, mode)?.as_bytes())?;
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
