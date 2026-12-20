//! Editor vocabularies are separated by dialect. Check the shape of a
//! vector or matrix suffix instead of enumerating every dimension.

use super::Shader;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Word {
    Name,
    Type(Type),
    Flow,
    Bool,
    Keyword,
    Structure,
    Buffer,
    Qualifier,
    Precision,
    Extension,
    Subroutine,
    Builtin,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Type {
    Scalar,
    Texture,
    Sampler,
    LegacyTexture,
    LegacySampler,
    Object,
    Ordered,
    Writable,
    Stream,
    String,
    State,
}

pub(super) fn classify(lang: Shader, word: &str) -> Word {
    match word {
        "true" | "false" => Word::Bool,
        "break" | "case" | "continue" | "default" | "discard" | "do" | "else" | "for" | "if"
        | "return" | "switch" | "while" => Word::Flow,
        "struct" => Word::Structure,
        "const" | "typedef" => Word::Keyword,
        "in" | "out" | "inout" | "uniform" | "shared" | "centroid" | "sample" | "noperspective"
        | "precise" | "volatile" => Word::Qualifier,
        "void" | "bool" | "int" | "uint" | "float" | "double" => Word::Type(Type::Scalar),
        _ => match lang {
            Shader::Glsl => glsl(word),
            Shader::Hlsl => hlsl(word),
        },
    }
}

fn glsl(word: &str) -> Word {
    match word {
        "precision" | "highp" | "mediump" | "lowp" => Word::Precision,
        "layout" | "attribute" | "varying" | "buffer" | "coherent" | "readonly" | "writeonly"
        | "patch" | "smooth" | "flat" | "invariant" | "restrict" => Word::Qualifier,
        "subroutine" => Word::Subroutine,
        "rayPayloadEXT" | "rayPayloadInEXT" | "hitAttributeEXT" | "callableDataEXT"
        | "callableDataInEXT" | "shaderRecordEXT" | "rayPayloadNV" | "rayPayloadInNV"
        | "hitAttributeNV" | "callableDataNV" | "callableDataInNV" | "shaderRecordNV" => {
            Word::Extension
        }
        "enum" | "extern" | "inline" | "sizeof" | "static" | "union" => Word::Keyword,
        "atomic_uint"
        | "sampler"
        | "samplerShadow"
        | "accelerationStructureEXT"
        | "rayQueryEXT"
        | "float16_t"
        | "int8_t"
        | "int16_t"
        | "int32_t"
        | "int64_t"
        | "uint8_t"
        | "uint16_t"
        | "uint32_t"
        | "uint64_t" => Word::Type(Type::Scalar),
        _ if word.starts_with("gl_") => Word::Builtin,
        _ if glsl_type(word) => Word::Type(Type::Scalar),
        _ => Word::Name,
    }
}

fn glsl_type(word: &str) -> bool {
    let bytes = word.as_bytes();
    match bytes {
        [prefix @ .., b'2'..=b'4', b'x', b'2'..=b'4'] => {
            return matches!(prefix, b"mat" | b"dmat" | b"f16mat");
        }
        [prefix @ .., b'2'..=b'4'] => {
            return matches!(
                prefix,
                b"vec"
                    | b"dvec"
                    | b"bvec"
                    | b"ivec"
                    | b"uvec"
                    | b"mat"
                    | b"dmat"
                    | b"f16vec"
                    | b"f16mat"
                    | b"i8vec"
                    | b"u8vec"
                    | b"i16vec"
                    | b"u16vec"
                    | b"i32vec"
                    | b"u32vec"
                    | b"i64vec"
                    | b"u64vec"
            );
        }
        _ => {}
    }
    let base = match bytes {
        [b'i' | b'u', b'i' | b's' | b't', ..] => &word[1..],
        _ => word,
    };
    let Some(shape) = base
        .strip_prefix("sampler")
        .or_else(|| base.strip_prefix("image"))
        .or_else(|| base.strip_prefix("texture"))
    else {
        return matches!(base, "subpassInput" | "subpassInputMS");
    };
    match shape {
        "1D" | "2D" | "3D" | "Cube" | "2DRect" | "1DArray" | "2DArray" | "Buffer" | "2DMS"
        | "2DMSArray" | "CubeArray" => true,
        "1DShadow" | "2DShadow" | "2DRectShadow" | "1DArrayShadow" | "2DArrayShadow"
        | "CubeShadow" | "CubeArrayShadow" => word.starts_with("sampler"),
        _ => false,
    }
}

fn hlsl(word: &str) -> Word {
    Word::Type(match word {
        "class" | "interface" | "namespace" => return Word::Structure,
        "cbuffer" | "tbuffer" => return Word::Buffer,
        "column_major" | "row_major" | "export" | "extern" | "globallycoherent" | "groupshared"
        | "inline" | "static" | "snorm" | "unorm" | "linear" | "nointerpolation" | "lineadj"
        | "line" | "point" | "triangle" | "triangleadj" => return Word::Qualifier,
        "matrix" | "vector" | "unsigned" | "dword" => Type::Scalar,
        "string" => Type::String,
        "Texture1D" | "Texture1DArray" | "Texture2D" | "Texture2DArray" | "Texture2DMS"
        | "Texture2DMSArray" | "Texture3D" | "TextureCube" | "TextureCubeArray" => Type::Texture,
        "texture2D" | "textureCUBE" => Type::LegacyTexture,
        "SamplerState" | "SamplerComparisonState" => Type::Sampler,
        "sampler" | "sampler1D" | "sampler2D" | "sampler3D" | "samplerCUBE" | "sampler_state" => {
            Type::LegacySampler
        }
        "AppendStructuredBuffer"
        | "Buffer"
        | "ByteAddressBuffer"
        | "ConstantBuffer"
        | "ConsumeStructuredBuffer"
        | "InputPatch"
        | "OutputPatch"
        | "StructuredBuffer"
        | "RaytracingAccelerationStructure"
        | "RayQuery"
        | "BuiltInTriangleIntersectionAttributes" => Type::Object,
        "LineStream" | "PointStream" | "TriangleStream" => Type::Stream,
        "BlendState" | "DepthStencilState" | "RasterizerState" => Type::State,
        _ if hlsl_numeric(word.as_bytes()) => Type::Scalar,
        _ if word.strip_prefix("RW").is_some_and(resource) => Type::Writable,
        _ if word.strip_prefix("RasterizerOrdered").is_some_and(resource) => Type::Ordered,
        _ => return Word::Name,
    })
}

fn hlsl_numeric(word: &[u8]) -> bool {
    let base = match word {
        [base @ .., b'1'..=b'4', b'x', b'1'..=b'4'] | [base @ .., b'1'..=b'4'] => base,
        _ => word,
    };
    matches!(
        base,
        b"bool"
            | b"int"
            | b"uint"
            | b"half"
            | b"float"
            | b"double"
            | b"min10float"
            | b"min12int"
            | b"min16float"
            | b"min16int"
            | b"min16uint"
            | b"float16_t"
            | b"float32_t"
            | b"float64_t"
            | b"int16_t"
            | b"int32_t"
            | b"int64_t"
            | b"uint16_t"
            | b"uint32_t"
            | b"uint64_t"
    )
}

fn resource(name: &str) -> bool {
    matches!(
        name,
        "Buffer"
            | "ByteAddressBuffer"
            | "StructuredBuffer"
            | "Texture1D"
            | "Texture1DArray"
            | "Texture2D"
            | "Texture2DArray"
            | "Texture3D"
    )
}
