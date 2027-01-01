//! File selection and language composition for the preview command.
//! All entries use public language types. Extensions, aliases and which
//! embedded languages to enable are choices made by this application.

use std::{error::Error, ffi::OsStr, path::Path};

use lumink::{EmbeddedHighlighter, Highlighter, Language, Mode, Theme, render_ansi};

use super::Result;
use Role::*;

// A script can be used in a template. A fence can contain any non-Markdown
// language, including a template that itself contains scripts.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Source,
    Script,
    Template,
    Markdown,
}

impl Role {
    fn contains(self, child: Self) -> bool {
        match self {
            Markdown => child != Markdown,
            Template => child == Script,
            Source | Script => false,
        }
    }
}

type Highlight = fn(Role, &str, &Theme<'_>, Mode) -> Result<String>;
type Register =
    fn(&mut EmbeddedHighlighter<'_>, &Theme<'_>, Mode, &'static [&'static str]) -> Result<()>;

pub(super) struct SourceLanguage {
    id: fn() -> &'static str,
    role: Role,
    extensions: &'static [&'static str],
    aliases: &'static [&'static str],
    highlight: Highlight,
    register: Register,
}

const fn language<L>(
    role: Role,
    extensions: &'static [&'static str],
    aliases: &'static [&'static str],
) -> SourceLanguage
where
    L: Language + Default + 'static,
    L::Error: Error + 'static,
{
    SourceLanguage {
        id: || L::default().metadata().language,
        role,
        extensions,
        aliases,
        highlight: |role, source, theme, mode| {
            let mut root = Highlighter::with_mode(L::default(), theme, mode)?;
            if matches!(role, Source | Script) {
                return Ok(root.highlight_ansi(source)?);
            }
            let mut host = embedded(root, role, theme, mode)?;
            Ok(render_ansi(host.highlight_document(source)?.styled()))
        },
        register: |host, theme, mode, aliases| {
            host.register_with_aliases(
                Highlighter::with_mode(L::default(), theme, mode)?,
                aliases,
            )?;
            Ok(())
        },
    }
}

fn embedded<L>(
    root: Highlighter<L>,
    role: Role,
    theme: &Theme<'_>,
    mode: Mode,
) -> Result<EmbeddedHighlighter<'static>>
where
    L: Language + 'static,
    L::Error: Error + 'static,
{
    let mut host = EmbeddedHighlighter::new(root);
    for child in LANGUAGES.iter().filter(|child| role.contains(child.role)) {
        (child.register)(&mut host, theme, mode, child.aliases)?;
    }
    Ok(host)
}

const LANGUAGES: &[SourceLanguage] = &[
    language::<lumink::go::Go>(Source, &["go"], &[]),
    language::<lumink::graphql::Graphql>(
        Source,
        &["graphql", "gql", "graphqls"],
        &["gql", "graphqls"],
    ),
    language::<lumink::lua::Lua>(Source, &["lua"], &[]),
    language::<lumink::markdown::Markdown>(
        Markdown,
        &["md", "markdown", "mdown", "mkd"],
        &["md", "mdown", "mkd"],
    ),
    language::<lumink::php::Php>(Source, &["php", "phtml", "phpt"], &[]),
    language::<lumink::python::Python>(Source, &["py", "pyi"], &["py", "pyi"]),
    language::<lumink::rust::Rust>(Source, &["rs"], &["rs"]),
    language::<lumink::toml::Toml>(Source, &["toml"], &[]),
    language::<lumink::yaml::Yaml>(Source, &["yaml", "yml"], &["yml"]),
    language::<lumink::typescript::TypeScript>(
        Script,
        &["ts", "mts", "cts"],
        &["ts", "mts", "cts"],
    ),
    language::<lumink::typescript::Tsx>(Script, &["tsx"], &["tsx"]),
    language::<lumink::typescript::JavaScript>(
        Script,
        &["js", "mjs", "cjs"],
        &["js", "mjs", "cjs"],
    ),
    language::<lumink::typescript::Jsx>(Script, &["jsx"], &["jsx"]),
    language::<lumink::json::Json>(Script, &["json"], &[]),
    language::<lumink::json::Jsonc>(Source, &["jsonc"], &[]),
    language::<lumink::ini::Ini>(Source, &["ini"], &[]),
    language::<lumink::dotenv::Dotenv>(Source, &["env", "dotenv"], &["env"]),
    language::<lumink::css::Css>(
        Source,
        &["css", "pcss", "postcss", "qss", "wxss"],
        &["pcss", "postcss", "qss", "wxss"],
    ),
    language::<lumink::scss::Scss>(Source, &["scss"], &[]),
    language::<lumink::less::Less>(Source, &["less"], &[]),
    language::<lumink::sass::Sass>(Source, &["sass"], &[]),
    language::<lumink::stylus::Stylus>(Source, &["styl", "stylus"], &["styl"]),
    language::<lumink::sh::Sh>(Source, &["sh"], &[]),
    language::<lumink::bash::Bash>(
        Source,
        &["bash"],
        &["shell", "shellscript", "bashrc", "bash-profile"],
    ),
    language::<lumink::zsh::Zsh>(Source, &["zsh"], &[]),
    language::<lumink::fish::Fish>(Source, &["fish"], &[]),
    language::<lumink::nushell::Nushell>(Source, &["nu"], &["nu"]),
    language::<lumink::powershell::PowerShell>(
        Source,
        &["ps1", "psd1", "psm1", "pwsh"],
        &["ps", "ps1", "psm1", "psd1", "pwsh"],
    ),
    language::<lumink::bat::Batch>(
        Source,
        &["bat", "cmd"],
        &["batch", "batchfile", "cmd", "dos"],
    ),
    language::<lumink::java::Java>(Source, &["java"], &[]),
    language::<lumink::apex::Apex>(Source, &["cls", "apex", "trigger"], &[]),
    language::<lumink::kotlin::Kotlin>(Source, &["kt", "kts"], &["kt", "kts", "kotlinscript"]),
    language::<lumink::groovy::Groovy>(
        Source,
        &["groovy", "gvy", "gradle", "jenkinsfile"],
        &["gradle", "jenkinsfile"],
    ),
    language::<lumink::scala::Scala>(
        Source,
        &["scala", "sc", "sbt", "mill"],
        &["sc", "sbt", "mill"],
    ),
    language::<lumink::csharp::CSharp>(
        Source,
        &["cs", "csx", "cake"],
        &["c#", "cs", "csx", "cake"],
    ),
    language::<lumink::fsharp::FSharp>(
        Source,
        &["fs", "fsx", "fsi", "fsscript"],
        &["f#", "fs", "fsx", "fsi", "fsscript"],
    ),
    language::<lumink::vb::VisualBasic>(Source, &["vb"], &["vbnet", "vb.net", "visualbasic"]),
    language::<lumink::razor::Razor>(Source, &["razor", "cshtml"], &["cshtml"]),
    language::<lumink::ksh::Ksh>(
        Source,
        &["ksh", "ksh93", "kshrc", "mksh", "mkshrc", "pdksh"],
        &["ksh93", "mksh", "pdksh", "kornshell"],
    ),
    language::<lumink::bats::Bats>(Source, &["bats"], &[]),
    language::<lumink::shellsession::ShellSession>(
        Source,
        &["shellsession"],
        &["console", "shell-session", "sh-session"],
    ),
    language::<lumink::awk::Awk>(Source, &["awk", "gawk"], &["gawk", "mawk", "nawk"]),
    language::<lumink::sed::Sed>(Source, &["sed"], &[]),
    language::<lumink::makefile::Makefile>(
        Source,
        &["mk", "mak", "make", "makefile"],
        &["make", "mk", "mak", "gnumakefile"],
    ),
    language::<lumink::just::Just>(Source, &["just", "justfile"], &["justfile"]),
    language::<lumink::dockerfile::Dockerfile>(
        Source,
        &["dockerfile", "containerfile"],
        &["docker", "containerfile"],
    ),
    language::<lumink::html::Html>(Template, &["html", "htm"], &["htm", "html-derivative"]),
    language::<lumink::xml::Xml>(
        Source,
        &[
            "xml", "xsd", "wsdl", "xaml", "axml", "plist", "csproj", "fsproj", "vbproj", "vcxproj",
            "props", "targets", "rss", "atom", "rdf",
        ],
        &["xsd", "wsdl", "xaml", "plist"],
    ),
    language::<lumink::svg::Svg>(Source, &["svg"], &[]),
    language::<lumink::xhtml::Xhtml>(Source, &["xhtml", "xht"], &["xht"]),
    language::<lumink::xslt::Xslt>(Source, &["xslt", "xsl"], &["xsl"]),
    language::<lumink::vue::Vue>(Template, &["vue"], &["vue-html"]),
    language::<lumink::wxml::Wxml>(Template, &["wxml"], &[]),
    language::<lumink::angular_html::AngularHtml>(
        Template,
        &["component.html", "ng.html"],
        &["angular", "ng-html", "ng"],
    ),
    language::<lumink::astro::Astro>(Template, &["astro"], &[]),
    language::<lumink::svelte::Svelte>(Template, &["svelte"], &[]),
    language::<lumink::handlebars::Handlebars>(
        Template,
        &["hbs", "hjs", "handlebars"],
        &["hbs", "hjs"],
    ),
    language::<lumink::mustache::Mustache>(
        Template,
        &["mustache", "mst", "mu", "stache"],
        &["mst", "stache"],
    ),
    language::<lumink::jinja::Jinja>(
        Template,
        &[
            "jinja",
            "jinja2",
            "j2",
            "jinja.html",
            "jinja2.html",
            "j2.html",
        ],
        &["jinja2", "j2", "jinja-html", "html-jinja"],
    ),
    language::<lumink::nunjucks::Nunjucks>(
        Template,
        &["nunjucks", "njk", "nunj", "nj"],
        &["njk", "nunj"],
    ),
    language::<lumink::twig::Twig>(Template, &["twig"], &[]),
    language::<lumink::django::Django>(
        Template,
        &["django", "djhtml", "htmldjango", "django.html"],
        &["django-html", "htmldjango", "djhtml"],
    ),
    language::<lumink::liquid::Liquid>(Template, &["liquid"], &["html-liquid"]),
    language::<lumink::erb::Erb>(
        Template,
        &["erb", "rhtml"],
        &["rhtml", "html.erb", "html+erb"],
    ),
    language::<lumink::ejs::Ejs>(Template, &["ejs"], &[]),
    language::<lumink::blade::Blade>(
        Template,
        &["blade", "blade.php"],
        &["laravel-blade", "blade.php"],
    ),
    language::<lumink::pug::Pug>(Source, &["pug", "jade"], &["jade"]),
    language::<lumink::haml::Haml>(Source, &["haml"], &[]),
    language::<lumink::slim::Slim>(Source, &["slim"], &[]),
    language::<lumink::templ::Templ>(Template, &["templ"], &[]),
    language::<lumink::sql::Sql>(Source, &["sql", "dsql"], &[]),
    language::<lumink::postgresql::PostgreSql>(
        Source,
        &[
            "pgsql",
            "psql",
            "plpgsql",
            "postgresql",
            "pg.sql",
            "postgres.sql",
            "postgresql.sql",
            "pgsql.sql",
        ],
        &["postgres", "pgsql", "psql", "plpgsql"],
    ),
    language::<lumink::mysql::MySql>(Source, &["mysql", "mysql.sql", "mariadb.sql"], &["mariadb"]),
    language::<lumink::sqlite::Sqlite>(Source, &["sqlite.sql", "sqlite3.sql"], &["sqlite3"]),
    language::<lumink::tsql::TSql>(
        Source,
        &["tsql", "tsql.sql", "mssql.sql"],
        &["mssql", "t-sql"],
    ),
    language::<lumink::plsql::PlSql>(
        Source,
        &["plsql", "pls", "plb", "pks", "pkb", "pck", "oracle.sql"],
        &["oracle", "pls", "pks", "pkb"],
    ),
    language::<lumink::bigquery::BigQuery>(
        Source,
        &["bqsql", "bigquery.sql", "bq.sql", "googlesql"],
        &["googlesql", "bqsql"],
    ),
    language::<lumink::snowflake::Snowflake>(Source, &["snowflake.sql"], &["snowflake-sql"]),
    language::<lumink::duckdb::DuckDb>(Source, &["duckdb.sql"], &["duckdb-sql"]),
    language::<lumink::cql::Cql>(Source, &["cql"], &["cassandra", "cassandraql"]),
    language::<lumink::cypher::Cypher>(Source, &["cypher", "cyp", "cy"], &["cyp", "cy"]),
    language::<lumink::kusto::Kusto>(Source, &["kusto", "kql", "csl"], &["kql", "csl"]),
    language::<lumink::surrealql::SurrealQl>(Source, &["surrealql", "surql"], &["surql"]),
    language::<lumink::sparql::Sparql>(Source, &["sparql", "rq"], &["rq"]),
    language::<lumink::turtle::Turtle>(Source, &["turtle", "ttl"], &["ttl"]),
    language::<lumink::c::C>(Source, &["c", "h"], &["h"]),
    language::<lumink::cpp::Cpp>(
        Source,
        &[
            "cpp", "c++", "cc", "cxx", "h++", "hh", "hpp", "hxx", "ipp", "ixx", "cppm", "tpp",
            "inl",
        ],
        &[
            "c++", "cc", "cxx", "h++", "hh", "hpp", "hxx", "ipp", "ixx", "cppm",
        ],
    ),
    language::<lumink::objective_c::ObjectiveC>(Source, &["m"], &["objc", "m"]),
    language::<lumink::objective_cpp::ObjectiveCpp>(
        Source,
        &["mm"],
        &["objcpp", "objc++", "objective-c++", "mm"],
    ),
    language::<lumink::cuda::Cuda>(Source, &["cu", "cuh"], &["cuda-cpp", "cu", "cuh"]),
    language::<lumink::opencl::OpenCl>(Source, &["cl"], &["opencl-c", "cl"]),
    language::<lumink::cmake::CMake>(Source, &["cmake", "cmake.in"], &["cmakelists"]),
    language::<lumink::glsl::Glsl>(
        Source,
        &[
            "glsl", "vert", "frag", "geom", "comp", "tesc", "tese", "mesh", "task", "rgen", "rint",
            "rahit", "rchit", "rmiss", "rcall", "glslv", "glslf", "glslg", "vshader", "fshader",
            "gshader",
        ],
        &["vert", "frag", "geom", "comp", "tesc", "tese"],
    ),
    language::<lumink::hlsl::Hlsl>(
        Source,
        &[
            "hlsl", "hlsli", "fx", "fxh", "vsh", "psh", "compute", "cginc",
        ],
        &["hlsli", "fx", "fxh"],
    ),
];

impl SourceLanguage {
    pub(super) fn id(&self) -> &'static str {
        (self.id)()
    }

    pub(super) fn highlight(&self, source: &str, theme: &Theme<'_>, mode: Mode) -> Result<String> {
        (self.highlight)(self.role, source, theme, mode)
    }

    pub(super) fn named(name: &OsStr) -> Result<&'static Self> {
        LANGUAGES
            .iter()
            .find(|language| {
                name == language.id() || language.aliases.iter().any(|alias| name == *alias)
            })
            .ok_or_else(|| {
                format!("unknown language {name:?}; see --help for supported language IDs").into()
            })
    }

    pub(super) fn for_path(path: &Path) -> Result<&'static Self> {
        let name = path.file_name().and_then(OsStr::to_str).unwrap_or_default();
        let prefix = name.split('.').next().unwrap_or_default();
        let special = match name {
            ".profile" => Some("sh"),
            ".bashrc" | ".bash_profile" | ".bash_login" | ".bash_logout" | ".bash_aliases"
            | "PKGBUILD" => Some("bash"),
            ".zshrc" | ".zprofile" | ".zshenv" | ".zlogin" | ".zlogout" => Some("zsh"),
            ".kshrc" | ".mkshrc" => Some("ksh"),
            ".env" => Some("dotenv"),
            ".justfile" => Some("just"),
            _ if name.starts_with(".env.") => Some("dotenv"),
            _ if name.eq_ignore_ascii_case("Jenkinsfile") => Some("groovy"),
            _ if ["Makefile", "GNUmakefile", "OCamlMakefile"]
                .iter()
                .any(|m| name.eq_ignore_ascii_case(m)) =>
            {
                Some("makefile")
            }
            _ if name.eq_ignore_ascii_case("Justfile") => Some("just"),
            _ if name.eq_ignore_ascii_case("CMakeLists.txt")
                || name.eq_ignore_ascii_case("CMakeLists.txt.in") =>
            {
                Some("cmake")
            }
            _ if prefix.eq_ignore_ascii_case("Dockerfile")
                || prefix.eq_ignore_ascii_case("Containerfile") =>
            {
                Some("dockerfile")
            }
            _ if matches!(path.extension().and_then(OsStr::to_str), Some("C" | "H")) => Some("cpp"),
            _ => None,
        };
        if let Some(id) = special {
            return Self::named(OsStr::new(id));
        }
        // Try longer suffixes first so index.blade.php, view.component.html
        // and schema.pg.sql retain their dialects. A dotfile with no other
        // extension still needs an explicit filename rule above.
        name.match_indices('.')
            .filter(|(i, _)| *i != 0)
            .map(|(i, _)| &name[i + 1..])
            .find_map(|ext| {
                LANGUAGES.iter().find(|language| {
                    language
                        .extensions
                        .iter()
                        .any(|candidate| candidate.eq_ignore_ascii_case(ext))
                })
            })
            .ok_or_else(|| {
                format!(
                    "cannot infer language for {}; use --language",
                    path.display()
                )
                .into()
            })
    }
}

pub(super) fn names() -> impl Iterator<Item = &'static str> {
    LANGUAGES.iter().map(SourceLanguage::id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn registered_names_and_paths_select_the_same_adapter() {
        for lang in LANGUAGES {
            for name in std::iter::once(lang.id()).chain(lang.aliases.iter().copied()) {
                assert_eq!(
                    SourceLanguage::named(OsStr::new(name)).unwrap().id(),
                    lang.id()
                );
            }
            for ext in lang.extensions {
                let path = PathBuf::from(format!("sample.{ext}"));
                assert_eq!(SourceLanguage::for_path(&path).unwrap().id(), lang.id());
            }
        }
    }

    #[test]
    fn markdown_fences_resolve_every_language_and_alias() {
        let mut source = String::new();
        let mut expected = Vec::new();
        for lang in LANGUAGES.iter().filter(|lang| Markdown.contains(lang.role)) {
            for name in std::iter::once(lang.id()).chain(lang.aliases.iter().copied()) {
                source.push_str(&format!("~~~{name}\r\n名\r\n~~~\r\n"));
                expected.push((name, lang.id()));
            }
        }
        for vscode_syntax in [None, Some(Vec::new())] {
            let theme = Theme {
                vscode_syntax,
                ..Theme::default()
            };
            let root = Highlighter::new(lumink::markdown::Markdown, &theme).unwrap();
            let mut host = embedded(root, Markdown, &theme, Mode::SyntaxOnly).unwrap();
            let document = host.highlight_document(&source).unwrap();
            let layers = &document.layers()[1..];
            for (layer, (name, id)) in layers.iter().zip(&expected) {
                let tokens = layer.tokens();
                assert_eq!(tokens.metadata().language, *id, "fence {name}");
                assert_eq!(tokens.source(), "名\r\n", "fence {name}");
            }
            assert_eq!(layers.len(), expected.len());
        }
    }

    #[test]
    fn filenames_and_compound_suffixes_preserve_dialects() {
        for (path, expected) in [
            ("Makefile", "makefile"),
            ("GNUmakefile", "makefile"),
            ("Justfile", "just"),
            (".justfile", "just"),
            ("Containerfile.dev", "dockerfile"),
            ("Dockerfile", "dockerfile"),
            ("deploy.Dockerfile", "dockerfile"),
            (".kshrc", "ksh"),
            ("PKGBUILD", "bash"),
            ("component.blade.php", "blade"),
            ("other.php", "php"),
            ("hello.component.html", "angular-html"),
            ("hello.html", "html"),
            ("hello.jinja.html", "jinja"),
            ("CMakeLists.txt", "cmake"),
            ("CMakeLists.txt.in", "cmake"),
            ("main.C", "cpp"),
            ("header.h", "c"),
            ("query.sqlite.sql", "sqlite"),
            ("migration.pg.sql", "postgresql"),
            ("query.sql", "sql"),
            ("schema.cql", "cql"),
            ("shader.frag", "glsl"),
            ("code.fs", "fsharp"),
        ] {
            assert_eq!(
                SourceLanguage::for_path(Path::new(path)).unwrap().id(),
                expected,
                "{path}"
            );
        }
        for path in ["database.sqlite", "database.duckdb"] {
            assert!(SourceLanguage::for_path(Path::new(path)).is_err());
        }
    }
}
