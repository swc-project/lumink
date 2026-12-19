//! Static word lists. Each entry has a spelling, a compact tag for context
//! decisions, and the matching leaf in VS Code's bundled C# grammar.
//! Contextual words are only promoted to their tags in the right position.

use crate::projection::Scopes;

macro_rules! vocabulary {
    ($ty:ident { $($tag:ident: $text:literal => $scope:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Eq, PartialEq)]
        pub(super) enum $ty { $($tag),+ }

        impl $ty {
            pub(super) fn lookup(text: &str) -> Option<Self> {
                match text {
                    $($text => Some(Self::$tag),)+
                    _ => None,
                }
            }

            pub(super) fn scopes(self) -> Scopes {
                match self {
                    $(Self::$tag => &[concat!($scope, ".cs")]),+
                }
            }
        }
    };
}

vocabulary!(Word {
    Bool: "bool" => "keyword.type.bool",
    Byte: "byte" => "keyword.type.byte",
    Sbyte: "sbyte" => "keyword.type.sbyte",
    Char: "char" => "keyword.type.char",
    Decimal: "decimal" => "keyword.type.decimal",
    Double: "double" => "keyword.type.double",
    Float: "float" => "keyword.type.float",
    Int: "int" => "keyword.type.int",
    Uint: "uint" => "keyword.type.uint",
    Nint: "nint" => "keyword.type.nint",
    Nuint: "nuint" => "keyword.type.nuint",
    Long: "long" => "keyword.type.long",
    Ulong: "ulong" => "keyword.type.ulong",
    Object: "object" => "keyword.type.object",
    Short: "short" => "keyword.type.short",
    Ushort: "ushort" => "keyword.type.ushort",
    String: "string" => "keyword.type.string",
    Void: "void" => "keyword.type.void",
    Dynamic: "dynamic" => "keyword.type.dynamic",
    Var: "var" => "storage.type.var",
    False: "false" => "constant.language.boolean.false",
    True: "true" => "constant.language.boolean.true",
    Null: "null" => "constant.language.null",
    Namespace: "namespace" => "storage.type.namespace",
    Class: "class" => "storage.type.class",
    Struct: "struct" => "storage.type.struct",
    Interface: "interface" => "storage.type.interface",
    Enum: "enum" => "storage.type.enum",
    Delegate: "delegate" => "storage.type.delegate",
    Record: "record" => "storage.type.record",
    Event: "event" => "storage.type.event",
    Operator: "operator" => "storage.type.operator",
    Get: "get" => "storage.type.accessor.get",
    Set: "set" => "storage.type.accessor.set",
    Init: "init" => "storage.type.accessor.init",
    Add: "add" => "storage.type.accessor.add",
    Remove: "remove" => "storage.type.accessor.remove",
    Public: "public" => "storage.modifier.public",
    Protected: "protected" => "storage.modifier.protected",
    Private: "private" => "storage.modifier.private",
    Internal: "internal" => "storage.modifier.internal",
    File: "file" => "storage.modifier.file",
    Abstract: "abstract" => "storage.modifier.abstract",
    Asynchronous: "async" => "storage.modifier.async",
    Const: "const" => "storage.modifier.const",
    Extern: "extern" => "storage.modifier.extern",
    Implicit: "implicit" => "storage.modifier.implicit",
    Explicit: "explicit" => "storage.modifier.explicit",
    New: "new" => "keyword.operator.expression.new",
    Override: "override" => "storage.modifier.override",
    Partial: "partial" => "storage.modifier.partial",
    Required: "required" => "storage.modifier.required",
    Readonly: "readonly" => "storage.modifier.readonly",
    Sealed: "sealed" => "storage.modifier.sealed",
    Static: "static" => "storage.modifier.static",
    Virtual: "virtual" => "storage.modifier.virtual",
    Volatile: "volatile" => "storage.modifier.volatile",
    Unsafe: "unsafe" => "storage.modifier.unsafe",
    Ref: "ref" => "storage.modifier.ref",
    Out: "out" => "storage.modifier.out",
    Scoped: "scoped" => "storage.modifier.scoped",
    Params: "params" => "storage.modifier.params",
    Global: "global" => "keyword.other.directive.global",
    Using: "using" => "keyword.other.directive.using",
    Alias: "alias" => "keyword.other.directive.alias",
    If: "if" => "keyword.control.conditional.if",
    Else: "else" => "keyword.control.conditional.else",
    Switch: "switch" => "keyword.control.conditional.switch",
    Case: "case" => "keyword.control.conditional.case",
    When: "when" => "keyword.control.conditional.when",
    Default: "default" => "keyword.control.conditional.default",
    For: "for" => "keyword.control.loop.for",
    Foreach: "foreach" => "keyword.control.loop.foreach",
    Do: "do" => "keyword.control.loop.do",
    While: "while" => "keyword.control.loop.while",
    In: "in" => "keyword.control.loop.in",
    Break: "break" => "keyword.control.flow.break",
    Continue: "continue" => "keyword.control.flow.continue",
    Goto: "goto" => "keyword.control.flow.goto",
    Return: "return" => "keyword.control.flow.return",
    Yield: "yield" => "keyword.control.flow.yield",
    Try: "try" => "keyword.control.exception.try",
    Catch: "catch" => "keyword.control.exception.catch",
    Finally: "finally" => "keyword.control.exception.finally",
    Throw: "throw" => "keyword.control.flow.throw",
    Checked: "checked" => "keyword.control.context.checked",
    Unchecked: "unchecked" => "keyword.control.context.unchecked",
    Fixed: "fixed" => "keyword.control.context.fixed",
    Lock: "lock" => "keyword.control.context.lock",
    As: "as" => "keyword.operator.expression.as",
    Await: "await" => "keyword.operator.expression.await",
    Nameof: "nameof" => "keyword.operator.expression.nameof",
    Sizeof: "sizeof" => "keyword.operator.expression.sizeof",
    Stackalloc: "stackalloc" => "keyword.operator.expression.stackalloc",
    Typeof: "typeof" => "keyword.operator.expression.typeof",
    This: "this" => "variable.language.this",
    Base: "base" => "variable.language.base",
    With: "with" => "keyword.operator.expression.with",
    Is: "is" => "keyword.operator.expression.pattern.is",
    And: "and" => "keyword.operator.expression.pattern.combinator.and",
    Not: "not" => "keyword.operator.expression.pattern.combinator.not",
    Or: "or" => "keyword.operator.expression.pattern.combinator.or",
    Where: "where" => "storage.modifier.where",
    Notnull: "notnull" => "keyword.other.constraint.notnull",
    Unmanaged: "unmanaged" => "keyword.other.constraint.unmanaged",
    From: "from" => "keyword.operator.expression.query.from",
    Let: "let" => "keyword.operator.expression.query.let",
    Orderby: "orderby" => "keyword.operator.expression.query.orderby",
    Ascending: "ascending" => "keyword.operator.expression.query.ascending",
    Descending: "descending" => "keyword.operator.expression.query.descending",
    Join: "join" => "keyword.operator.expression.query.join",
    Into: "into" => "keyword.operator.expression.query.into",
    Equals: "equals" => "keyword.operator.expression.query.equals",
    On: "on" => "keyword.operator.expression.query.on",
    Select: "select" => "keyword.operator.expression.query.select",
    By: "by" => "keyword.operator.expression.query.by",
    Group: "group" => "keyword.operator.expression.query.group",
});

impl Word {
    pub(super) fn builtin(self) -> bool {
        use Word::*;
        matches!(
            self,
            Bool | Byte
                | Sbyte
                | Char
                | Decimal
                | Double
                | Float
                | Int
                | Uint
                | Nint
                | Nuint
                | Long
                | Ulong
                | Object
                | Short
                | Ushort
                | String
                | Void
        )
    }
}

vocabulary!(Directive {
    Define: "define" => "keyword.preprocessor.define",
    Undef: "undef" => "keyword.preprocessor.undef",
    If: "if" => "keyword.preprocessor.if",
    Else: "else" => "keyword.preprocessor.else",
    Elif: "elif" => "keyword.preprocessor.elif",
    Endif: "endif" => "keyword.preprocessor.endif",
    Region: "region" => "keyword.preprocessor.region",
    Endregion: "endregion" => "keyword.preprocessor.endregion",
    Error: "error" => "keyword.preprocessor.error",
    Warning: "warning" => "keyword.preprocessor.warning",
    Line: "line" => "keyword.preprocessor.line",
    Default: "default" => "keyword.preprocessor.default",
    Hidden: "hidden" => "keyword.preprocessor.hidden",
    Pragma: "pragma" => "keyword.preprocessor.pragma",
    Disable: "disable" => "keyword.preprocessor.disable",
    Restore: "restore" => "keyword.preprocessor.restore",
    Checksum: "checksum" => "keyword.preprocessor.checksum",
    Ref: "r" => "keyword.preprocessor.r",
    Load: "load" => "keyword.preprocessor.load",
});
