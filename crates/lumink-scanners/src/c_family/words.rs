//! Case-sensitive word candidates for the C-family scanner. Declarations,
//! member access and other contextual uses are decided at the call site.
//!
//! Sources: Zed crates/grammars/src/{c,cpp}/highlights.scm, Akzestia/objcpp
//! 1.0.1, VS Code's cpp and objective-c 10.0.0 grammars (including NVIDIA
//! cuda-cpp 81e88eae) and Galarius/vscode-opencl 0.10.2. Dialect boundaries
//! follow Clang's TokenKinds.def and the Khronos OpenCL C type vocabulary.

use super::CFamily;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Word {
    Keyword,
    Control,
    Type,
    Storage,
    Operator,
    Constant,
    Boolean,
    Builtin,
    Modifier,
}

pub(super) fn classify(dialect: CFamily, word: &str) -> Option<Word> {
    use CFamily::*;
    if let Some(kind) = common(dialect, word) {
        return Some(kind);
    }
    match dialect {
        C => c(word),
        Cpp => cpp(word),
        ObjectiveC => objc(word).or_else(|| c(word)),
        ObjectiveCpp => objc(word).or_else(|| cpp(word)),
        Cuda => cuda(word).or_else(|| cpp(word)),
        OpenCl => opencl(word).or_else(|| c(word)),
    }
}

fn common(dialect: CFamily, word: &str) -> Option<Word> {
    use Word::*;
    Some(match word {
        "if" | "else" | "switch" | "case" | "default" | "for" | "while" | "do" | "break"
        | "continue" | "goto" | "return" => Control,
        "enum" | "struct" | "typedef" | "union" | "asm" | "__asm" | "__asm__" | "_Pragma" => {
            Keyword
        }
        "void" | "bool" | "char" | "double" | "float" | "int" | "long" | "short" | "signed"
        | "unsigned" | "wchar_t" | "char16_t" | "char32_t" | "__int8" | "__int16" | "__int32"
        | "__int64" | "__int128" | "__float128" | "_Float16" | "__fp16" => Type,
        "extern" | "inline" | "register" | "static" | "__inline" | "__inline__" | "__thread" => {
            Storage
        }
        "const" | "volatile" | "__const" | "__const__" | "__volatile" | "__volatile__"
        | "__restrict" | "__restrict__" | "__declspec" | "__attribute" | "__attribute__"
        | "__cdecl" | "__stdcall" | "__fastcall" | "__vectorcall" | "__forceinline"
        | "_Nonnull" | "_Nullable" | "_Null_unspecified" => Modifier,
        "sizeof" | "__typeof" | "__typeof__" => Operator,
        "NULL" => Constant,
        "__func__" | "__FILE__" | "__LINE__" | "__DATE__" | "__TIME__" | "__COUNTER__" => Constant,
        "__FUNCTION__" | "__PRETTY_FUNCTION__" => Constant,
        "__STDC__" | "__STDC_VERSION__" => Constant,
        "true" | "false" => Boolean,

        // C23 and C++ share these spellings. OpenCL C targets a separate
        // C revision, where 'constexpr' and 'nullptr' can still be names.
        "alignas" | "constexpr" if dialect != CFamily::OpenCl => Modifier,
        "alignof" if dialect != CFamily::OpenCl => Operator,
        "nullptr" if dialect != CFamily::OpenCl => Constant,
        "thread_local" if dialect != CFamily::OpenCl => Storage,
        "static_assert" if dialect != CFamily::OpenCl => Builtin,

        // Exact typedefs are useful even without a symbol table. Do not
        // promote arbitrary identifiers just because they end in '_t'.
        "size_t" | "ssize_t" | "ptrdiff_t" | "intptr_t" | "uintptr_t" | "intmax_t"
        | "uintmax_t" | "int8_t" | "int16_t" | "int32_t" | "int64_t" | "uint8_t" | "uint16_t"
        | "uint32_t" | "uint64_t" | "int_fast8_t" | "int_fast16_t" | "int_fast32_t"
        | "int_fast64_t" | "uint_fast8_t" | "uint_fast16_t" | "uint_fast32_t" | "uint_fast64_t"
        | "int_least8_t" | "int_least16_t" | "int_least32_t" | "int_least64_t"
        | "uint_least8_t" | "uint_least16_t" | "uint_least32_t" | "uint_least64_t" | "time_t"
        | "clock_t" | "off_t" | "pid_t" | "uid_t" | "gid_t" | "mode_t" | "va_list" | "FILE"
        | "pthread_t" | "pthread_mutex_t" | "pthread_cond_t" | "pthread_attr_t"
        | "pthread_rwlock_t" => Type,

        _ => return None,
    })
}

fn c(word: &str) -> Option<Word> {
    use Word::*;
    Some(match word {
        "_Generic" => Keyword,
        "_Bool" | "_Complex" | "_Imaginary" | "_BitInt" | "_Decimal32" | "_Decimal64"
        | "_Decimal128" | "atomic_bool" | "atomic_char" | "atomic_uchar" | "atomic_schar"
        | "atomic_short" | "atomic_ushort" | "atomic_int" | "atomic_uint" | "atomic_long"
        | "atomic_ulong" | "atomic_llong" | "atomic_ullong" | "atomic_flag" | "atomic_intptr_t"
        | "atomic_uintptr_t" | "atomic_size_t" | "atomic_ptrdiff_t" | "memory_order" => Type,
        "auto" | "_Thread_local" => Storage,
        "_Alignas" | "_Atomic" | "_Noreturn" | "restrict" => Modifier,
        "_Alignof" | "typeof" | "typeof_unqual" => Operator,
        "_Static_assert" => Builtin,
        _ => return None,
    })
}

fn cpp(word: &str) -> Option<Word> {
    use Word::*;
    Some(match word {
        "class" | "namespace" | "template" | "typename" | "using" | "operator" | "concept"
        | "requires" | "export" | "import" | "module" => Keyword,
        "catch" | "throw" | "try" | "co_await" | "co_return" | "co_yield" => Control,
        "auto" | "char8_t" => Type,
        "consteval" | "constinit" | "explicit" | "final" | "friend" | "mutable" | "override"
        | "private" | "protected" | "public" | "virtual" => Modifier,
        "and" | "and_eq" | "bitand" | "bitor" | "compl" | "not" | "not_eq" | "or" | "or_eq"
        | "xor" | "xor_eq" | "new" | "delete" | "noexcept" | "typeid" | "decltype"
        | "const_cast" | "dynamic_cast" | "reinterpret_cast" | "static_cast" => Operator,
        "this" => Builtin,
        "__cplusplus" => Constant,
        _ => return None,
    })
}

fn objc(word: &str) -> Option<Word> {
    use Word::*;
    Some(match word {
        "@class" | "@interface" | "@implementation" | "@protocol" | "@end" | "@import" => Keyword,
        "@property" | "@synthesize" | "@dynamic" | "@selector" | "@defs" | "@encode" => Keyword,
        "@compatibility_alias" | "@synchronized" | "@autoreleasepool" => Keyword,
        "@try" | "@catch" | "@finally" | "@throw" | "__try" | "__catch" | "__finally" => Control,
        "@public" | "@protected" | "@private" | "@package" | "@required" | "@optional" => Modifier,
        "__block" | "__weak" | "__strong" | "__autoreleasing" | "__unsafe_unretained" => Modifier,
        "__bridge" | "__bridge_retained" | "__bridge_transfer" => Modifier,
        "__kindof" | "__covariant" | "__contravariant" | "__nullable" | "__nonnull"
        | "_Nullable_result" | "nullable" | "nonnull" => Modifier,
        "IBOutlet" | "IBInspectable" | "IB_DESIGNABLE" => Modifier,
        "BOOL" | "Class" | "id" | "IMP" | "SEL" | "instancetype" | "NSInteger" | "NSUInteger"
        | "CGFloat" | "CGPoint" | "CGRect" | "CGSize" | "IBAction" => Type,
        "self" | "super" | "@available" | "__builtin_available" => Builtin,
        "YES" | "NO" | "@YES" | "@NO" => Boolean,
        "nil" | "Nil" | "__OBJC__" => Constant,
        _ => return None,
    })
}

// Many of these words are also ordinary selector names. Restrict them
// to the attribute list immediately following @property.
pub(super) fn is_property_attribute(word: &str) -> bool {
    matches!(
        word,
        "getter"
            | "setter"
            | "readonly"
            | "readwrite"
            | "assign"
            | "retain"
            | "copy"
            | "nonatomic"
            | "atomic"
            | "strong"
            | "weak"
            | "unsafe_unretained"
            | "nonnull"
            | "nullable"
            | "null_resettable"
            | "null_unspecified"
            | "class"
            | "direct"
    )
}

fn cuda(word: &str) -> Option<Word> {
    use Word::*;
    Some(match word {
        "__global__" | "__host__" | "__device__" | "__constant__" | "__managed__"
        | "__shared__" | "__forceinline__" | "__noinline__" | "__align__" | "__launch_bounds__"
        | "__grid_constant__" | "__cluster_dims__" => Modifier,
        "threadIdx" | "blockIdx" | "blockDim" | "gridDim" | "warpSize" => Builtin,
        "__syncthreads" | "__syncthreads_count" | "__syncthreads_and" | "__syncthreads_or" => {
            Builtin
        }
        "__syncwarp" | "__activemask" => Builtin,
        "__threadfence" | "__threadfence_block" | "__threadfence_system" => Builtin,
        "__shfl_sync" | "__shfl_up_sync" | "__shfl_down_sync" | "__shfl_xor_sync" => Builtin,
        "dim3" | "uchar" | "ushort" | "uint" | "ulong" => Type,
        "half" | "half2" | "__half" | "__half2" | "__nv_bfloat16" | "__nv_bfloat162" => Type,
        "cudaError_t" | "cudaStream_t" | "cudaEvent_t" | "cudaDeviceProp" => Type,
        "cudaTextureObject_t" | "cudaSurfaceObject_t" => Type,
        "__CUDACC__" | "__CUDA_ARCH__" | "cudaSuccess" => Constant,
        _ if vector_type(CFamily::Cuda, word) => Type,
        _ => return None,
    })
}

fn opencl(word: &str) -> Option<Word> {
    use Word::*;
    Some(match word {
        "__kernel" | "kernel" | "__global" | "global" | "__local" | "local" | "__private"
        | "private" | "__constant" | "constant" | "__generic" | "generic" | "__read_only"
        | "read_only" | "__write_only" | "write_only" | "__read_write" | "read_write" => Modifier,
        "uchar" | "ushort" | "uint" | "ulong" | "half" | "pipe" | "sampler_t" => Type,
        "image1d_t" | "image1d_buffer_t" | "image1d_array_t" | "image2d_t" | "image2d_array_t"
        | "image3d_t" => Type,
        "image2d_depth_t"
        | "image2d_array_depth_t"
        | "image2d_msaa_t"
        | "image2d_msaa_depth_t"
        | "image2d_array_msaa_t"
        | "image2d_array_msaa_depth_t" => Type,
        "event_t" | "clk_event_t" | "queue_t" | "ndrange_t" | "reserve_id_t"
        | "cl_mem_fence_flags" => Type,
        "atomic_float" | "atomic_double" | "memory_scope" => Type,
        "get_work_dim" | "get_global_size" | "get_global_id" | "get_global_offset"
        | "get_local_size" | "get_local_id" | "get_num_groups" | "get_group_id" => Builtin,
        "get_enqueued_local_size" | "get_global_linear_id" | "get_local_linear_id" => Builtin,
        "get_sub_group_id"
        | "get_sub_group_local_id"
        | "get_sub_group_size"
        | "get_num_sub_groups" => Builtin,
        "barrier"
        | "work_group_barrier"
        | "sub_group_barrier"
        | "mem_fence"
        | "read_mem_fence"
        | "write_mem_fence"
        | "atomic_work_item_fence" => Builtin,
        "read_imagef" | "read_imagei" | "read_imageui" | "read_imageh" | "write_imagef"
        | "write_imagei" | "write_imageui" | "write_imageh" => Builtin,
        "CLK_LOCAL_MEM_FENCE" | "CLK_GLOBAL_MEM_FENCE" | "CLK_IMAGE_MEM_FENCE" => Constant,
        "__OPENCL_C_VERSION__" => Constant,
        _ if vector_type(CFamily::OpenCl, word) => Type,
        _ => return None,
    })
}

fn vector_type(dialect: CFamily, word: &str) -> bool {
    use CFamily::*;
    let base = match (dialect, word.as_bytes()) {
        (Cuda, [base @ .., b'1'..=b'4'])
        | (OpenCl, [base @ .., b'2'..=b'4' | b'8'])
        | (OpenCl, [base @ .., b'1', b'6']) => base,
        _ => return false,
    };
    match base {
        b"char" | b"uchar" | b"short" | b"ushort" | b"int" | b"uint" | b"long" | b"ulong"
        | b"float" | b"double" => true,
        b"longlong" | b"ulonglong" => dialect == Cuda,
        b"half" => dialect == OpenCl,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{CFamily::*, Word::*, classify, is_property_attribute};

    #[test]
    fn shared_words_are_exact_and_case_sensitive() {
        for dialect in [C, Cpp, ObjectiveC, ObjectiveCpp, Cuda, OpenCl] {
            for (word, kind) in [
                ("typedef", Keyword),
                ("return", Control),
                ("unsigned", Type),
                ("uint_fast16_t", Type),
                ("static", Storage),
                ("volatile", Modifier),
                ("sizeof", Operator),
                ("NULL", Constant),
                ("true", Boolean),
            ] {
                assert_eq!(classify(dialect, word), Some(kind), "{dialect:?} {word}");
            }
            for word in ["", "IF", "False", "if_", "struct名", "uint96_t", "mount_t"] {
                assert_eq!(classify(dialect, word), None, "{dialect:?} {word}");
            }
        }
    }

    #[test]
    fn c_and_cpp_extensions_follow_their_host_dialect() {
        for dialect in [C, ObjectiveC, OpenCl] {
            assert_eq!(classify(dialect, "auto"), Some(Storage));
            assert_eq!(classify(dialect, "_Generic"), Some(Keyword));
            assert_eq!(classify(dialect, "concept"), None);
            assert_eq!(classify(dialect, "and_eq"), None);
        }
        for dialect in [Cpp, ObjectiveCpp, Cuda] {
            assert_eq!(classify(dialect, "auto"), Some(Type));
            assert_eq!(classify(dialect, "concept"), Some(Keyword));
            assert_eq!(classify(dialect, "and_eq"), Some(Operator));
            assert_eq!(classify(dialect, "co_await"), Some(Control));
            assert_eq!(classify(dialect, "_Generic"), None);
        }
        assert_eq!(classify(C, "typeof_unqual"), Some(Operator));
        assert_eq!(classify(C, "nullptr"), Some(Constant));
        assert_eq!(classify(OpenCl, "nullptr"), None);
    }

    #[test]
    fn objective_c_directives_and_property_attributes_have_distinct_contexts() {
        for dialect in [ObjectiveC, ObjectiveCpp] {
            assert_eq!(classify(dialect, "@interface"), Some(Keyword));
            assert_eq!(classify(dialect, "interface"), None);
            assert_eq!(classify(dialect, "id"), Some(Type));
            assert_eq!(classify(dialect, "YES"), Some(Boolean));
            assert_eq!(classify(dialect, "@throw"), Some(Control));
            assert_eq!(classify(dialect, "self"), Some(Builtin));
            assert_eq!(classify(dialect, "copy"), None);
        }
        assert!(is_property_attribute("copy"));
        assert!(is_property_attribute("nonatomic"));
        assert!(!is_property_attribute("interface"));
        assert_eq!(classify(C, "@interface"), None);
        assert_eq!(classify(Cpp, "id"), None);
    }

    #[test]
    fn kernel_qualifiers_dimensions_and_vector_widths_do_not_leak() {
        for (dialect, other, qualifier, builtin) in [
            (Cuda, OpenCl, "__global__", "threadIdx"),
            (OpenCl, Cuda, "__global", "get_global_id"),
        ] {
            assert_eq!(classify(dialect, qualifier), Some(Modifier));
            assert_eq!(classify(dialect, builtin), Some(Builtin));
            assert_eq!(classify(other, qualifier), None);
            assert_eq!(classify(other, builtin), None);
            assert_eq!(classify(dialect, "float3"), Some(Type));
            assert_eq!(classify(dialect, "int32"), None);
            assert_eq!(classify(dialect, "前缀4"), None);
        }
        assert_eq!(classify(Cuda, "longlong1"), Some(Type));
        assert_eq!(classify(Cuda, "float16"), None);
        assert_eq!(classify(OpenCl, "float1"), None);
        assert_eq!(classify(OpenCl, "float16"), Some(Type));
        assert_eq!(classify(OpenCl, "half8"), Some(Type));
        assert_eq!(classify(OpenCl, "image2d_array_t"), Some(Type));
        assert_eq!(classify(Cpp, "uint4"), None);
    }
}
