//! GLSL scopes from stef-levesque/vscode-shader 1.1.5, HLSL scopes
//! from VS Code's hlsl extension (tgjones/shaders-tmLanguage 87c0dca3).

use super::{Part, Role, Shader, Use, Word, words::Type};
use crate::{ascii, projection::Scopes};

pub(super) fn vscode(lang: Shader, part: Part<'_>) -> Scopes {
    match lang {
        Shader::Glsl => glsl(part.role),
        Shader::Hlsl => hlsl(part.role),
    }
}

fn glsl(role: Role<'_>) -> Scopes {
    match role {
        Role::LineComment => &["comment.line.double-slash.glsl"],
        Role::LineMarker => &["punctuation.definition.comment.glsl"],
        Role::BlockComment => &["comment.block.glsl"],
        Role::BlockBegin => &["punctuation.definition.comment.block.begin.glsl"],
        Role::BlockEnd => &["punctuation.definition.comment.block.end.glsl"],
        Role::DirectiveLine => &["keyword.directive.preprocessor.glsl"],
        Role::Magnitude { .. } => &["constant.numeric.glsl"],
        Role::Symbol("++" | "--") => &["keyword.operator.increment-or-decrement.glsl"],
        Role::Symbol("~" | "&" | "|" | "^" | "<<" | ">>") => &["keyword.operator.bitwise.glsl"],
        Role::Symbol(
            "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "<<=" | ">>=" | "|=" | "&=" | "^=",
        ) => &["keyword.operator.assignment.glsl"],
        Role::Symbol("==" | "!=" | "<" | ">" | "<=" | ">=") => {
            &["keyword.operator.comparative.glsl"]
        }
        Role::Symbol("?" | ":") => &["keyword.operator.ternary.glsl"],
        Role::Sign | Role::Symbol("+" | "-" | "*" | "/" | "%" | "!" | "&&" | "||" | "^^") => {
            &["keyword.operator.arithmetic.glsl"]
        }
        Role::Word("sampler" | "const", _, _) => &["storage.modifier.glsl"],
        Role::Word(_, Word::Qualifier | Word::Extension, _) => &["storage.modifier.glsl"],
        Role::Word(_, Word::Precision, _) => &["storage.modifier.precision.glsl"],
        Role::Word(_, Word::Flow, _) => &["keyword.control.glsl"],
        // texture2D is both a Vulkan resource type and a legacy sampling call.
        Role::Word(name, _, Use::Function) if glsl_intrinsic(name) => &["support.function.glsl"],
        Role::Word(_, Word::Type(_) | Word::Structure, _) => &["storage.type.glsl"],
        Role::Word(name, Word::Builtin, _) if name.starts_with("gl_Max") => {
            &["support.constant.glsl"]
        }
        Role::Word(_, Word::Builtin, _) => &["support.variable.glsl"],
        Role::Word(
            "__LINE__"
            | "__FILE__"
            | "__VERSION__"
            | "GL_core_profile"
            | "GL_es_profile"
            | "GL_compatibility_profile",
            _,
            _,
        ) => &["constant.macro.predefined.glsl"],
        _ => &[],
    }
}

fn glsl_intrinsic(name: &str) -> bool {
    match name {
        "radians"
        | "degrees"
        | "sin"
        | "cos"
        | "tan"
        | "asin"
        | "acos"
        | "atan"
        | "sinh"
        | "cosh"
        | "tanh"
        | "asinh"
        | "acosh"
        | "atanh"
        | "pow"
        | "exp"
        | "exp2"
        | "log"
        | "log2"
        | "sqrt"
        | "inversesqrt"
        | "abs"
        | "sign"
        | "floor"
        | "trunc"
        | "round"
        | "roundEven"
        | "ceil"
        | "fract"
        | "mod"
        | "modf"
        | "min"
        | "max"
        | "clamp"
        | "mix"
        | "step"
        | "smoothstep"
        | "isnan"
        | "isinf"
        | "floatBitsToInt"
        | "floatBitsToUint"
        | "intBitsToFloat"
        | "uintBitsToFloat"
        | "fma"
        | "frexp"
        | "ldexp"
        | "length"
        | "distance"
        | "dot"
        | "cross"
        | "normalize"
        | "faceforward"
        | "reflect"
        | "refract"
        | "matrixCompMult"
        | "outerProduct"
        | "transpose"
        | "determinant"
        | "inverse"
        | "lessThan"
        | "lessThanEqual"
        | "greaterThan"
        | "greaterThanEqual"
        | "equal"
        | "notEqual"
        | "any"
        | "all"
        | "not"
        | "noise1"
        | "noise2"
        | "noise3"
        | "noise4"
        | "ftransform"
        | "texture"
        | "textureSize"
        | "textureQueryLod"
        | "textureQueryLevels"
        | "textureSamples"
        | "textureProj"
        | "textureLod"
        | "textureOffset"
        | "texelFetch"
        | "texelFetchOffset"
        | "textureProjOffset"
        | "textureLodOffset"
        | "textureProjLod"
        | "textureProjLodOffset"
        | "textureGrad"
        | "textureGradOffset"
        | "textureProjGrad"
        | "textureProjGradOffset"
        | "textureGather"
        | "textureGatherOffset"
        | "textureGatherOffsets"
        | "textureCube"
        | "textureCubeLod"
        | "imageSize"
        | "imageSamples"
        | "imageLoad"
        | "imageStore"
        | "dFdx"
        | "dFdy"
        | "fwidth"
        | "dFdxFine"
        | "dFdyFine"
        | "fwidthFine"
        | "dFdxCoarse"
        | "dFdyCoarse"
        | "fwidthCoarse"
        | "barrier"
        | "memoryBarrier"
        | "memoryBarrierImage"
        | "memoryBarrierBuffer"
        | "memoryBarrierShared"
        | "groupMemoryBarrier"
        | "EmitVertex"
        | "EndPrimitive" => true,
        _ => {
            let Some((base, suffix)) = name.split_once('D') else {
                return false;
            };
            matches!(
                base,
                "texture1" | "texture2" | "texture3" | "shadow1" | "shadow2"
            ) && matches!(suffix, "" | "Lod" | "Proj" | "ProjLod")
        }
    }
}

fn hlsl(role: Role<'_>) -> Scopes {
    match role {
        Role::LineComment => &["comment.line.double-slash.hlsl"],
        Role::BlockComment => &["comment.line.block.hlsl"],
        Role::DirectiveLine => &["keyword.preprocessor.hlsl"],
        Role::String => &["string.quoted.double.hlsl"],
        Role::Escape => &["constant.character.escape.hlsl"],
        Role::Magnitude { hex: true } => &["constant.numeric.hex.hlsl"],
        Role::Magnitude { hex: false } => &["constant.numeric.decimal.hlsl"],
        Role::Word(name, _, Use::Semantic) => semantic(name),
        Role::Word(_, Word::Type(ty), _) => hlsl_type(ty),
        Role::Word(_, Word::Bool, _) => &["constant.language.hlsl"],
        Role::Word(_, Word::Flow, _) => &["keyword.control.hlsl"],
        Role::Word("compile", _, _) => &["keyword.control.fx.hlsl"],
        Role::Word("typedef", _, _) => &["keyword.typealias.hlsl"],
        Role::Defined | Role::Word(_, _, Use::Function | Use::MacroFunction | Use::Prototype) => {
            &["support.function.hlsl"]
        }
        Role::Word(_, Word::Structure | Word::Buffer, _) => &["storage.type.structured.hlsl"],
        Role::Word("snorm" | "unorm", _, _) => &["storage.modifier.float.hlsl"],
        Role::Word(
            "centroid" | "linear" | "nointerpolation" | "noperspective" | "sample",
            _,
            _,
        ) => &["storage.modifier.interpolation.hlsl"],
        Role::Word("line" | "lineadj" | "point" | "triangle" | "triangleadj", _, _) => {
            &["storage.modifier.geometryshader.hlsl"]
        }
        Role::Word("register" | "packoffset", _, _) => &["storage.modifier.postfix.hlsl"],
        Role::Word("const", _, _) | Role::Word(_, Word::Qualifier, _) => &["storage.modifier.hlsl"],
        Role::Word("technique" | "Technique" | "technique10" | "technique11" | "pass", _, _) => {
            &["storage.type.fx.technique.hlsl"]
        }
        Role::Word("TRUE" | "FALSE" | "NULL", _, _) => &["support.constant.property-value.fx.hlsl"],
        _ => &[],
    }
}

fn hlsl_type(ty: Type) -> Scopes {
    match ty {
        Type::Scalar => &["storage.type.basic.hlsl"],
        Type::Texture => &["support.type.texture.hlsl"],
        Type::Sampler => &["support.type.sampler.hlsl"],
        Type::LegacySampler => &["support.type.sampler.legacy.hlsl"],
        Type::LegacyTexture => &["support.type.texture.legacy.hlsl"],
        Type::Object => &["support.type.object.hlsl"],
        Type::Ordered => &["support.type.object.rasterizerordered.hlsl"],
        Type::Writable => &["support.type.object.rw.hlsl"],
        Type::Stream => &["support.type.object.geometryshader.hlsl"],
        Type::State => &["support.type.fx.hlsl"],
        Type::String => &["support.type.other.hlsl"],
    }
}

fn semantic(name: &str) -> Scopes {
    // Only semantic names are case insensitive. Preserve custom names and
    // let the host distinguish a semantic from the right arm of a ternary.
    let base = name.trim_end_matches(|ch: char| ch.is_ascii_digit());
    let index = &name.as_bytes()[base.len()..];
    let mut folded = [0; 32];
    let Some(base) = ascii::lowercase(base, &mut folded) else {
        return &[];
    };
    match (base, index) {
        ("position" | "positiont" | "fog" | "vface" | "vpos", [])
        | (
            "binormal" | "blendindices" | "blendweight" | "color" | "normal" | "psize" | "tangent"
            | "texcoord" | "tessfactor" | "depth",
            _,
        ) => &["support.variable.semantic.hlsl"],
        (
            "sv_clipdistance" | "sv_culldistance" | "sv_depthgreaterequal" | "sv_depthlessequal",
            _,
        )
        | ("sv_target", [] | [b'0'..=b'7'])
        | (
            "sv_coverage"
            | "sv_depth"
            | "sv_instanceid"
            | "sv_isfrontface"
            | "sv_position"
            | "sv_primitiveid"
            | "sv_rendertargetarrayindex"
            | "sv_sampleindex"
            | "sv_stencilref"
            | "sv_vertexid"
            | "sv_viewportarrayindex",
            [],
        ) => &["support.variable.semantic.sm4.hlsl"],
        (
            "sv_dispatchthreadid"
            | "sv_domainlocation"
            | "sv_groupid"
            | "sv_groupindex"
            | "sv_groupthreadid"
            | "sv_gsinstanceid"
            | "sv_insidetessfactor"
            | "sv_outputcontrolpointid"
            | "sv_tessfactor",
            [],
        ) => &["support.variable.semantic.sm5.hlsl"],
        ("sv_innercoverage", []) => &["support.variable.semantic.sm5_1.hlsl"],
        _ => &[],
    }
}
