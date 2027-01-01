use super::{captures, stacks};
use lumink_core::{InvalidOutput, Language};
use lumink_scanners::{glsl::Glsl, hlsl::Hlsl};

#[test]
fn glsl_layout_and_version_use_distinct_preprocessor_boundaries() {
    let source = "  #version 450 core\r\nlayout(location=0) in vec3 pos;";
    assert_eq!(
        captures(Glsl, source),
        [
            ("#version", "keyword"),
            ("layout", "type.qualifier"),
            ("location", "variable"),
            ("=", "operator"),
            ("0", "number"),
            ("in", "type.qualifier"),
            ("vec3", "type"),
            ("pos", "variable"),
            (";", "operator"),
        ]
    );
    let root = "source.glsl";
    let modifier = "storage.modifier.glsl";
    let number = "constant.numeric.glsl";
    assert_eq!(
        stacks(Glsl, source),
        [
            (
                "  #version",
                vec![root, "keyword.directive.preprocessor.glsl"]
            ),
            (" ", vec![root]),
            ("450", vec![root, number]),
            (" core", vec![root]),
            ("layout", vec![root, modifier]),
            ("(location", vec![root]),
            ("=", vec![root, "keyword.operator.assignment.glsl"]),
            ("0", vec![root, number]),
            (") ", vec![root]),
            ("in", vec![root, modifier]),
            (" ", vec![root]),
            ("vec3", vec![root, "storage.type.glsl"]),
            (" pos;", vec![root]),
        ]
    );
}

#[test]
fn glsl_preserves_overlapping_builtin_and_constructor_roles() {
    let source = "void main(){gl_Position = vec4(normalize(p.xyz), 1.0);}";
    assert_eq!(
        captures(Glsl, source),
        [
            ("void", "type"),
            ("main", "variable"),
            ("main", "function"),
            ("gl_Position", "variable"),
            ("gl_Position", "variable.builtin"),
            ("=", "operator"),
            ("vec4", "variable"),
            ("vec4", "function"),
            ("normalize", "variable"),
            ("normalize", "function"),
            ("p", "variable"),
            (".", "operator"),
            ("xyz", "property"),
            ("1.0", "number"),
            (";", "operator"),
        ]
    );
    let root = "source.glsl";
    assert_eq!(
        stacks(Glsl, source),
        [
            ("void", vec![root, "storage.type.glsl"]),
            (" main(){", vec![root]),
            ("gl_Position", vec![root, "support.variable.glsl"]),
            (" ", vec![root]),
            ("=", vec![root, "keyword.operator.assignment.glsl"]),
            (" ", vec![root]),
            ("vec4", vec![root, "storage.type.glsl"]),
            ("(", vec![root]),
            ("normalize", vec![root, "support.function.glsl"]),
            ("(p.xyz), ", vec![root]),
            ("1.0", vec![root, "constant.numeric.glsl"]),
            (");}", vec![root]),
        ]
    );
}

#[test]
fn glsl_interface_block_keeps_its_field_context_across_directives() {
    let source = "uniform Light {\n#ifdef COLOR\nvec3 color;\n#endif\nfloat scale;\n} lamp;";
    assert_eq!(
        captures(Glsl, source),
        [
            ("uniform", "type.qualifier"),
            ("Light", "variable"),
            ("#ifdef", "keyword"),
            ("COLOR", "variable"),
            ("COLOR", "constant"),
            ("vec3", "type"),
            ("color", "property"),
            (";", "operator"),
            ("#endif", "keyword"),
            ("float", "type"),
            ("scale", "property"),
            (";", "operator"),
            ("lamp", "variable"),
            (";", "operator"),
        ]
    );
}

#[test]
fn logical_lines_hide_macro_bodies_only_for_the_zed_projection() {
    let source =
        "#define SUM(a,b) ((a) + \\\r\n (b))\r\n#if defined(FLAG)\n#include \"inc.h\"\n#endif";
    assert_eq!(
        captures(Glsl, source),
        [
            ("#define", "keyword"),
            ("SUM", "variable"),
            ("SUM", "function.special"),
            ("SUM", "constant"),
            ("a", "variable"),
            ("b", "variable"),
            ("#if", "keyword"),
            ("FLAG", "variable"),
            ("FLAG", "constant"),
            ("#include", "keyword"),
            ("\"inc.h\"", "string"),
            ("#endif", "keyword"),
        ]
    );
    assert_eq!(
        captures(Hlsl, source),
        [
            ("SUM", "variable"),
            ("(", "punctuation.bracket"),
            ("a", "variable"),
            ("b", "variable"),
            (")", "punctuation.bracket"),
            ("(", "punctuation.bracket"),
            ("FLAG", "variable"),
            (")", "punctuation.bracket"),
            ("\"inc.h\"", "string"),
        ]
    );
    assert!(
        stacks(Glsl, source)
            .contains(&("+", vec!["source.glsl", "keyword.operator.arithmetic.glsl"]))
    );
}

#[test]
fn hlsl_semantics_and_method_calls_keep_both_identifier_roles() {
    let source = "float4 f(float2 uv : TEXCOORD0) : SV_Target { return T.Sample(s, uv); }";
    let bracket = "punctuation.bracket";
    assert_eq!(
        captures(Hlsl, source),
        [
            ("float4", "type"),
            ("f", "variable"),
            ("f", "function"),
            ("(", bracket),
            ("float2", "type"),
            ("uv", "variable"),
            ("TEXCOORD0", "variable"),
            ("TEXCOORD0", "type"),
            (")", bracket),
            ("SV_Target", "variable"),
            ("SV_Target", "type"),
            ("{", bracket),
            ("return", "keyword"),
            ("T", "variable"),
            ("Sample", "property"),
            ("Sample", "function"),
            ("(", bracket),
            ("s", "variable"),
            ("uv", "variable"),
            (")", bracket),
            ("}", bracket),
        ]
    );
    let root = "source.hlsl";
    let function = "support.function.hlsl";
    let ty = "storage.type.basic.hlsl";
    assert_eq!(
        stacks(Hlsl, source),
        [
            ("float4", vec![root, ty]),
            (" ", vec![root]),
            ("f", vec![root, function]),
            ("(", vec![root]),
            ("float2", vec![root, ty]),
            (" uv : ", vec![root]),
            ("TEXCOORD0", vec![root, "support.variable.semantic.hlsl"]),
            (") : ", vec![root]),
            (
                "SV_Target",
                vec![root, "support.variable.semantic.sm4.hlsl"]
            ),
            (" { ", vec![root]),
            ("return", vec![root, "keyword.control.hlsl"]),
            (" T.", vec![root]),
            ("Sample", vec![root, function]),
            ("(s, uv); }", vec![root]),
        ]
    );
}

#[test]
fn hlsl_resources_attributes_and_ternaries_do_not_consume_semantics() {
    let source = "RWTexture2D<unorm float4> result : register(u0);\n\
                  [numthreads(8, 8, 1)] void main(uint3 id : sv_dispatchThreadID) {\n\
                  result[id.xy] = ok ? rgba(id) : COLOR0;\n}";
    let selected: Vec<_> = stacks(Hlsl, source)
        .into_iter()
        .filter(|(word, _)| {
            matches!(
                *word,
                "RWTexture2D"
                    | "unorm"
                    | "float4"
                    | "register"
                    | "numthreads"
                    | "sv_dispatchThreadID"
                    | "COLOR0"
            )
        })
        .collect();
    let root = "source.hlsl";
    assert_eq!(
        selected,
        [
            ("RWTexture2D", vec![root, "support.type.object.rw.hlsl"]),
            ("unorm", vec![root, "storage.modifier.float.hlsl"]),
            ("float4", vec![root, "storage.type.basic.hlsl"]),
            ("register", vec![root, "support.function.hlsl"]),
            ("numthreads", vec![root, "support.function.hlsl"]),
            (
                "sv_dispatchThreadID",
                vec![root, "support.variable.semantic.sm5.hlsl"]
            ),
        ]
    );
    let zed = captures(Hlsl, source);
    assert!(zed.contains(&("sv_dispatchThreadID", "type")));
    assert!(zed.contains(&("COLOR0", "variable")));
    assert!(!zed.contains(&("COLOR0", "type")));
}

#[test]
fn dimensions_and_resource_families_are_dialect_specific() {
    let source = "mat3x4 dmat2 image2D samplerCubeArrayShadow min16float3 float4x4 RasterizerOrderedTexture2D texture2D vec5 float5 float4x0 float4x4y";
    fn scoped(
        lang: impl Language<Error = InvalidOutput>,
        source: &str,
    ) -> Vec<(&str, &'static str)> {
        stacks(lang, source)
            .into_iter()
            .filter_map(|(word, path)| (path.len() > 1).then(|| (word, *path.last().unwrap())))
            .collect::<Vec<_>>()
    }
    assert_eq!(
        scoped(Glsl, source),
        [
            ("mat3x4", "storage.type.glsl"),
            ("dmat2", "storage.type.glsl"),
            ("image2D", "storage.type.glsl"),
            ("samplerCubeArrayShadow", "storage.type.glsl"),
            ("texture2D", "storage.type.glsl"),
        ]
    );
    assert_eq!(
        stacks(Glsl, "texture2D(s, uv)")[0],
        ("texture2D", vec!["source.glsl", "support.function.glsl"])
    );
    assert_eq!(
        scoped(Hlsl, source),
        [
            ("min16float3", "storage.type.basic.hlsl"),
            ("float4x4", "storage.type.basic.hlsl"),
            (
                "RasterizerOrderedTexture2D",
                "support.type.object.rasterizerordered.hlsl"
            ),
            ("texture2D", "support.type.texture.legacy.hlsl"),
        ]
    );
}

#[test]
fn signed_literals_and_suffixes_have_complete_ranges() {
    let gl = "double y = -1.0lf + 2.e-2 + .25f; uint x = 0xFEu;";
    let hl = "half x = -0.5h; uint mask = 0xFFu; float y = x-2.0F;";
    fn numbers(lang: impl Language<Error = InvalidOutput>, text: &str) -> Vec<&str> {
        captures(lang, text)
            .into_iter()
            .filter_map(|(word, kind)| (kind == "number").then_some(word))
            .collect::<Vec<_>>()
    }
    assert_eq!(numbers(Glsl, gl), ["-1.0lf", "2.e-2", ".25f", "0xFEu"]);
    assert_eq!(numbers(Hlsl, hl), ["-0.5h", "0xFFu", "2.0F"]);
    let root = "source.hlsl";
    let paths = stacks(Hlsl, hl);
    assert!(paths.contains(&("0.5h", vec![root, "constant.numeric.decimal.hlsl"])));
    assert!(paths.contains(&("0xFFu", vec![root, "constant.numeric.hex.hlsl"])));
}

#[test]
fn comments_and_escapes_survive_unicode_and_truncation() {
    let gl = "/*α*/ // Ω\r\n/*";
    let root = "source.glsl";
    let block = "comment.block.glsl";
    let line = "comment.line.double-slash.glsl";
    let open = "punctuation.definition.comment.block.begin.glsl";
    assert_eq!(
        stacks(Glsl, gl),
        [
            ("/*", vec![root, block, open]),
            ("α", vec![root, block]),
            (
                "*/",
                vec![root, block, "punctuation.definition.comment.block.end.glsl"]
            ),
            (" ", vec![root]),
            (
                "//",
                vec![root, line, "punctuation.definition.comment.glsl"]
            ),
            (" Ω", vec![root, line]),
            ("/*", vec![root, block, open]),
        ]
    );
    let hl = "#include \"テスト\\\"pass.hlsli\" // end\r\n";
    let root = "source.hlsl";
    let string = "string.quoted.double.hlsl";
    assert_eq!(
        stacks(Hlsl, hl),
        [
            ("#include", vec![root, "keyword.preprocessor.hlsl"]),
            (" ", vec![root]),
            ("\"テスト", vec![root, string]),
            ("\\\"", vec![root, string, "constant.character.escape.hlsl"]),
            ("pass.hlsli\"", vec![root, string]),
            (" ", vec![root]),
            ("// end", vec![root, "comment.line.double-slash.hlsl"]),
        ]
    );
    super::check_prefixes(Glsl, gl);
    super::check_prefixes(Hlsl, hl);
}

#[test]
fn hlsl_prototypes_and_custom_semantics_keep_their_identifier_boundaries() {
    let source = "float4 shade(float2 uv : TEXCOORD0) : SV_Target7;\n\
                  float4 result : SV_Target8;\n\
                  float4 main() : SV_Target { return shade(uv); }";
    let zed: Vec<_> = captures(Hlsl, source)
        .into_iter()
        .filter(|(word, _)| *word == "shade")
        .collect();
    assert_eq!(
        zed,
        [
            ("shade", "variable"),
            ("shade", "variable"),
            ("shade", "function")
        ]
    );
    let semantics: Vec<_> = stacks(Hlsl, source)
        .into_iter()
        .filter(|(_, path)| {
            path.last()
                .unwrap()
                .starts_with("support.variable.semantic.")
        })
        .map(|(word, _)| word)
        .collect();
    assert_eq!(semantics, ["TEXCOORD0", "SV_Target7", "SV_Target"]);
}
