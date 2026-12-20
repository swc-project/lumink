//! Check scanner output before core validation or theme composition.

use std::cmp::Reverse;

use lumink_core::{InvalidOutput, Language, Mode, TokenStreams};
use lumink_scanners::*;

fn check(language: &mut dyn Language<Error = InvalidOutput>, source: &str, mode: Mode) {
    let meta = language.metadata();
    let id = meta.language;
    let TokenStreams::Zed { captures, semantic } = language.collect_tokens(source, mode).unwrap()
    else {
        panic!("expected Zed captures for {id}");
    };
    assert!(semantic.is_empty());
    assert!(
        captures.is_sorted_by_key(|c| (c.range.start, Reverse(c.range.end))),
        "{id} {source:?}"
    );
    for capture in captures {
        let range = capture.range.start as usize..capture.range.end as usize;
        assert!(
            !range.is_empty() && source.get(range).is_some(),
            "{id} {source:?}"
        );
        assert!(!meta.capture_names[capture.kind.0 as usize].is_empty());
    }

    let TokenStreams::Vscode { syntax, semantic } = language
        .collect_vscode_tokens(source, mode)
        .unwrap()
        .unwrap_or_else(|error| panic!("{id} {source:?} {error}"))
    else {
        panic!("expected VS Code scopes for {id}");
    };
    assert!(semantic.is_empty());
    let mut end = 0;
    for (range, stack) in syntax.runs() {
        let range = range.start as usize..range.end as usize;
        assert!(!stack.is_empty() && !range.is_empty());
        assert!(
            source[end..range.start]
                .trim_matches(['\r', '\n'])
                .is_empty(),
            "{id} {source:?}"
        );
        end = range.end;
        assert!(!source[range].contains(['\r', '\n']), "{id} {source:?}");
    }
    assert!(
        source[end..].trim_matches(['\r', '\n']).is_empty(),
        "{id} {source:?}"
    );
}

fn exercise(mut language: impl Language<Error = InvalidOutput> + Default, sample: &str) {
    assert_eq!(
        language.metadata().modes,
        [Mode::SyntaxOnly, Mode::Combined]
    );
    assert!(matches!(
        language.collect_semantic_tokens(sample),
        Err(InvalidOutput::UnsupportedMode(Mode::SemanticOnly))
    ));
    check(&mut language, sample, Mode::Combined);
    for (at, _) in sample.char_indices() {
        check(&mut language, &sample[..at], Mode::SyntaxOnly);
    }
    for input in [
        "\u{feff}\r\n\0👋\r",
        &"$(\"[{@(".repeat(128),
        &"/*".repeat(256),
    ] {
        check(&mut language, input, Mode::SyntaxOnly);
    }
}

#[test]
fn scanners_recover_at_utf8_boundaries_and_eof() {
    exercise(ini::Ini, "[配置]\r\nname = 'a\\b' ; 👋");
    exercise(dotenv::Dotenv, "export NAME=\"👋${HOME}/目录\" # greeting");
    exercise(
        css::Css,
        ".名:hover { color: var(--色, #369); width: calc(100% - 1px) }",
    );
    exercise(
        scss::Scss,
        "$x: 1; .item-#{$x} { &:hover { content: '👋' } }",
    );
    exercise(
        less::Less,
        "@x: 1; .item-@{x} { background: url('/图.png') }",
    );
    exercise(sass::Sass, ".名\r\n  color: rgb(1, 2, 3)\r\n  // 👋");
    exercise(stylus::Stylus, "色 = #369\n.名\n  color 色");
    exercise(sh::Sh, "cat <<-END\r\n\t${NAME:-你好}\r\n\tEND\r\n");
    exercise(
        bash::Bash,
        "if [[ $x == 📦* ]]; then echo \"$(f ${x[1]})\"; fi",
    );
    exercise(zsh::Zsh, "print -r -- \"${(U)name}👋\"");
    exercise(
        fish::Fish,
        "for x in (string split / $dir)\n echo \"$(f $x[1])名\"\nend",
    );
    exercise(
        nushell::Nushell,
        "let x = [{名: 1}]; $x | where 名 > 0 | get 名",
    );
    exercise(
        powershell::PowerShell,
        "$x = @\"\r\n🎨 $($env:HOME)\r\n\"@\r\n",
    );
    exercise(
        bat::Batch,
        "@echo off\r\nfor %%i in (你好) do (echo %%~i %PATH%)",
    );
    exercise(
        java::Java,
        "record 地址(String 城市) { String label() { return \"🏠\" + 城市; } }",
    );
    exercise(
        apex::Apex,
        "List<Account> rows = [SELECT Id FROM Account WHERE Name = :名];",
    );
    exercise(
        groovy::Groovy,
        "tasks.register('build') { println \"路径 ${file.name}\" }",
    );
    exercise(
        kotlin::Kotlin,
        "fun hi(名: String) = \"\"\"👋 ${名.trim()}\"\"\"",
    );
    exercise(
        scala::Scala,
        "case class 人(名: String) { def hello = s\"👋 ${名.trim}\" }",
    );
    exercise(
        csharp::CSharp,
        "class C { string M(int 数) => $\"数量 {数:00}\"; }",
    );
    exercise(fsharp::FSharp, "let f (x: 'a) = (* 注 (* 👋 *) *) $\"{x}\"");
    exercise(
        vb::VisualBasic,
        "Dim 值 As Integer = &HFF\r\nConsole.WriteLine($\"数值 {值}\")",
    );
    exercise(
        razor::Razor,
        "@if (show) { <p class=\"@css\">👋 @Model.Format(名)</p> }",
    );
}

#[test]
fn shell_and_recipe_boundaries() {
    exercise(ksh::Ksh, "typeset -A map=( [名]=42 )\nprint \"${map[名]}\"");
    exercise(
        bats::Bats,
        "@test \"测试\" { run echo \"$x\"; [ \"$status\" -eq 0 ]; }",
    );
    exercise(
        shellsession::ShellSession,
        "$ printf '%s' \"$名\"\r\n# output\n名",
    );
    exercise(
        awk::Awk,
        "BEGIN { FS=\":\" }\r\n$1 ~ /[名/]/ { print $(NF-1), $2 / 2 }",
    );
    exercise(sed::Sed, "1,/名/s#\\([a-z]\\+\\)#\\1💡#gp\n");
    exercise(
        makefile::Makefile,
        "all: $(SRC:.c=.o)\r\n\t@echo \"$(目录): $$HOME\"",
    );
    exercise(just::Just, "run name:\r\n  @-echo \"👋 {{name}} $USER\"");
    exercise(
        dockerfile::Dockerfile,
        "FROM busybox AS 名\r\nRUN echo \"${\\\n}\" && echo \"$HOME\"\r\n",
    );
}

#[test]
fn markup_and_template_boundaries() {
    exercise(
        html::Html,
        "<!doctype html><p title=\"名 &amp;\">🎨</p><script>f(`${名}`)</script>",
    );
    exercise(
        xml::Xml,
        "<?xml version=\"1.0\"?><名 xmlns:x=\"a\"><![CDATA[👋]]></名>",
    );
    exercise(
        svg::Svg,
        "<svg><style>.名 { fill:#abc }</style><path d=\"M1 1\"/></svg>",
    );
    exercise(
        xhtml::Xhtml,
        "<html><br/><span class=\"名\">&amp;</span></html>",
    );
    exercise(xslt::Xslt, "<xsl:value-of select=\"/名/@id\"/>");
    exercise(
        vue::Vue,
        "<template><i :title=\"label\">👋 {{ name }}</i></template><script lang=\"ts\">const 名: number=1</script>",
    );
    exercise(
        wxml::Wxml,
        "<view wx:if=\"{{user}}\">名 {{user.name}}</view>",
    );
    exercise(
        angular_html::AngularHtml,
        "@if (ready) { <p (click)=\"send($event)\">{{ 名 | json }}</p> }",
    );
    exercise(
        astro::Astro,
        "---\nconst 名 = '🎨'\n---\n<Panel title={名}>{items.map(x => <i>{x}</i>)}</Panel>",
    );
    exercise(svelte::Svelte, "{#each items as 名}<p>{名.text}</p>{/each}");
    exercise(
        handlebars::Handlebars,
        "<i title=\"{{名}}\">{{#each rows}}{{this.名}}{{/each}}</i>",
    );
    exercise(
        mustache::Mustache,
        "{{= « » =}}<i title=\"«名»\">«#ok»🎨«/ok»</i>",
    );
    exercise(
        jinja::Jinja,
        "{% for 名 in users %}<p>{{ 名 | upper }}</p>{% endfor %}",
    );
    exercise(
        nunjucks::Nunjucks,
        "{% if 名 %}<i>{{ 名 | escape }}</i>{% endif %}",
    );
    exercise(
        twig::Twig,
        "{{ 名 | default(\"你好\") }}{% verbatim %}{{user}}{% endverbatim %}",
    );
    exercise(
        django::Django,
        "{% load i18n %}{% trans \"名\" %}{{ user.name|default:\"无\" }}",
    );
    exercise(
        liquid::Liquid,
        "{% style %}.名{color: {{ settings.color }}}{% endstyle %}",
    );
    exercise(
        erb::Erb,
        "<a href=\"<%= @user.url %>\"><% if ok %>你好<% end %></a>",
    );
    exercise(ejs::Ejs, "<% if (ok) { %><p><%= user.名 %></p><% } %>");
    exercise(
        blade::Blade,
        "@if ($x)<x-item :name=\"$x\">你好 {{ $x }}</x-item>@endif",
    );
    exercise(pug::Pug, "mixin hi(name)\n  p.名 Hi #{name}\n+hi('👋')");
    exercise(haml::Haml, "%p.名{title: user.name} 你好 #{@user.name}");
    exercise(slim::Slim, "p class=\"名\" 你好 #{@user.name}");
    exercise(
        templ::Templ,
        "package demo\ntempl Hello(name string) { <p title={ name }>👋 { name }</p> }",
    );
}

#[test]
fn query_and_data_boundaries() {
    exercise(
        sql::Sql,
        "SELECT \"名\", count(*) FROM users WHERE a = '你好' AND b IS NULL",
    );
    exercise(
        postgresql::PostgreSql,
        "DO $q$ BEGIN RAISE NOTICE '名'; END $q$;\nSELECT $1::text;",
    );
    exercise(
        mysql::MySql,
        "SELECT `名`, @@version FROM db.t WHERE a = ? # 👋",
    );
    exercise(
        sqlite::Sqlite,
        "SELECT [名] FROM [t] WHERE id = ?2 OR k = :key",
    );
    exercise(tsql::TSql, "DECLARE @名 int; SELECT [a]]b] FROM #t;\r\nGO");
    exercise(
        plsql::PlSql,
        "BEGIN dbms_output.put_line(q'[你好]'); END;\n/",
    );
    exercise(
        bigquery::BigQuery,
        "SELECT `p.d.名`, STRUCT(1 AS a) FROM UNNEST([@x])",
    );
    exercise(
        snowflake::Snowflake,
        "SELECT payload:名::string FROM t QUALIFY row_number() OVER ()=1;",
    );
    exercise(
        duckdb::DuckDb,
        "FROM '名.csv' SELECT * EXCLUDE (n) WHERE key = $1",
    );
    exercise(
        cql::Cql,
        "SELECT 名 FROM ks.t WHERE id = ? ALLOW FILTERING;",
    );
    exercise(
        cypher::Cypher,
        "MATCH (甲:人 {name: $名})-[r:关系]->(乙) RETURN 乙.属性",
    );
    exercise(
        kusto::Kusto,
        "let d=dynamic({\"名\":[1,true,null]});\r\nT | where t > ago(5m) | project-away extra",
    );
    exercise(
        surrealql::SurrealQl,
        "RELATE person:⟨雪⟩->likes->post:1 SET data = fn::x($auth.id);",
    );
    exercise(
        sparql::Sparql,
        "SELECT ?名 WHERE { ?s <urn:a> ?名 . FILTER(?名 < 10) }",
    );
    exercise(
        turtle::Turtle,
        "@prefix e: <urn:名#> . e:s e:p \"你好\"@zh .",
    );
}

#[test]
fn c_and_build_boundaries() {
    exercise(
        c::C,
        "#define 名(x) ((x)+1)\nint main(void){ return 名(1); }",
    );
    exercise(
        cpp::Cpp,
        "template<class T> auto 名(T t){return R\"sql(你好)sql\"; }",
    );
    exercise(
        objective_c::ObjectiveC,
        "@interface 名 : NSObject\n@property NSString *name;\n@end",
    );
    exercise(
        objective_cpp::ObjectiveCpp,
        "auto v = [obj 名:@\"你好\"]; std::vector<int> a;",
    );
    exercise(
        cuda::Cuda,
        "__global__ void 名(float* x) { x[threadIdx.x] = 1.f; }\n名<<<1,2>>>(a);",
    );
    exercise(
        opencl::OpenCl,
        "__kernel void 名(__global float *p){ p[get_global_id(0)]=0; }",
    );
    exercise(
        cmake::CMake,
        "set(X \"${pre_${i}}:$ENV{HOME}\")\nmessage([==[名]==])\nfoo($<$<CONFIG:Debug>:${v}>)",
    );
    exercise(
        glsl::Glsl,
        "#version 450\nlayout(location=0) in vec3 名;\nvoid main(){gl_Position=vec4(名,1.0);}",
    );
    exercise(
        hlsl::Hlsl,
        "float4 名(float2 uv : TEXCOORD0) : SV_Target { return half4(uv,0,1); }",
    );
}

#[test]
fn scripts_use_original_offsets_in_both_projections() {
    use lumink_core::SyntaxMode;
    let text = "前🎨<script lang=tsx>const x = <i>名</i>;</script><script type='text/plain'>1</script><script>foo()";
    for language in [
        &mut html::Html as &mut dyn Language<Error = InvalidOutput>,
        &mut vue::Vue,
        &mut wxml::Wxml,
        &mut svelte::Svelte,
        &mut astro::Astro,
        &mut angular_html::AngularHtml,
        &mut blade::Blade,
        &mut jinja::Jinja,
        &mut twig::Twig,
        &mut django::Django,
        &mut nunjucks::Nunjucks,
        &mut liquid::Liquid,
        &mut erb::Erb,
        &mut ejs::Ejs,
        &mut mustache::Mustache,
        &mut handlebars::Handlebars,
    ] {
        for syntax in [SyntaxMode::Zed, SyntaxMode::Vscode] {
            let output = language
                .collect_embedded_tokens(text, Mode::SyntaxOnly, syntax)
                .unwrap()
                .unwrap();
            let regions = output
                .embedded
                .iter()
                .map(|r| {
                    (
                        r.language_id,
                        &text[r.range.start as usize..r.range.end as usize],
                    )
                })
                .collect::<Vec<_>>();
            assert_eq!(
                regions,
                [
                    ("typescriptreact", "const x = <i>名</i>;"),
                    ("javascript", "foo()")
                ],
                "{}",
                language.metadata().language
            );
        }
    }
    let templ = "package 名\ntempl Hello() { <script>foo()</script> }";
    let regions = templ::Templ
        .collect_embedded_tokens(templ, Mode::SyntaxOnly, SyntaxMode::Zed)
        .unwrap()
        .unwrap()
        .embedded;
    assert_eq!(regions.len(), 1);
    let r = regions[0].range;
    assert_eq!(&templ[r.start as usize..r.end as usize], "foo()");
}
