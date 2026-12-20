use super::{Collector, range, scopes};
use lumink_core::ByteRange;
use mago_span::HasSpan;
use mago_syntax::{cst::*, walker::Walker};

pub(super) struct Contexts;

impl<'ast, 'arena, 'source> Walker<'ast, 'arena, Collector<'source>> for Contexts {
    fn walk_in_attribute_list(
        &self,
        node: &'ast AttributeList<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.node(node, scopes!("meta.attribute.php"));
        plan.name(&node.hash_left_bracket, scopes!());
        plan.name(&node.right_bracket, scopes!());
    }
    fn walk_in_attribute(&self, node: &'ast Attribute<'arena>, plan: &mut Collector<'source>) {
        plan.qualified(&node.name, scopes!("support.attribute.php"), true);
        if let Some(args) = &node.argument_list {
            plan.argument_delimiters(args.left_parenthesis, args.right_parenthesis);
        }
    }
    fn walk_in_try_catch_clause(
        &self,
        node: &'ast TryCatchClause<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.layer(
            (node.r#catch.span().start.offset..node.right_parenthesis.end.offset).into(),
            scopes!("meta.catch.php"),
        );
        // The hint precedes the catch body, so nested catches replace this
        // context only after its entire hint has been visited.
        plan.exception_hint = Some(range(node.hint.span()));
        plan.name(
            &node.left_parenthesis,
            scopes!("punctuation.definition.parameters.begin.bracket.round.php"),
        );
        plan.name(
            &node.right_parenthesis,
            scopes!("punctuation.definition.parameters.end.bracket.round.php"),
        );
    }
    fn walk_in_match(&self, node: &'ast Match<'arena>, plan: &mut Collector<'source>) {
        plan.node(node, scopes!("meta.match-statement.php"));
        plan.name(&node.r#match, scopes!("keyword.control.match.php"));
        plan.name(
            &node.left_parenthesis,
            scopes!("punctuation.definition.match-expression.begin.bracket.round.php"),
        );
        plan.name(
            &node.right_parenthesis,
            scopes!("punctuation.definition.match-expression.end.bracket.round.php"),
        );
        plan.name(
            &node.left_brace,
            scopes!("punctuation.definition.section.match-block.begin.bracket.curly.php"),
        );
        plan.name(
            &node.right_brace,
            scopes!("punctuation.definition.section.match-block.end.bracket.curly.php"),
        );
    }
    fn walk_in_match_expression_arm(
        &self,
        node: &'ast MatchExpressionArm<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.name(&node.arrow, scopes!("keyword.definition.arrow.php"));
    }
    fn walk_in_match_default_arm(
        &self,
        node: &'ast MatchDefaultArm<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.name(&node.arrow, scopes!("keyword.definition.arrow.php"));
    }
    fn walk_in_goto(&self, node: &'ast Goto<'arena>, plan: &mut Collector<'source>) {
        plan.name(&node.label, scopes!("support.other.php"));
    }
    fn walk_in_label(&self, node: &'ast Label<'arena>, plan: &mut Collector<'source>) {
        plan.name(&node.name, scopes!("entity.name.goto-label.php"));
        plan.name(&node.colon, scopes!());
    }
    fn walk_in_trait_use(&self, node: &'ast TraitUse<'arena>, plan: &mut Collector<'source>) {
        let end = match &node.specification {
            TraitUseSpecification::Abstract(spec) => spec.0.span().start.offset,
            TraitUseSpecification::Concrete(spec) => spec.right_brace.end.offset,
        };
        plan.layer(
            ByteRange {
                start: node.r#use.span().start.offset,
                end,
            },
            scopes!("meta.use.php"),
        );
        for name in node.trait_names.iter() {
            plan.class_name(name);
        }
        if let TraitUseSpecification::Concrete(spec) = &node.specification {
            plan.use_braces(spec.left_brace, spec.right_brace);
        }
    }
    fn walk_in_trait_use_alias_adaptation(
        &self,
        node: &'ast TraitUseAliasAdaptation<'arena>,
        plan: &mut Collector<'source>,
    ) {
        if let TraitUseMethodReference::Identifier(name) = &node.method_reference {
            plan.name(name, scopes!("entity.name.function.php"));
        }
        plan.name(&node.r#as, scopes!("keyword.other.use-as.php"));
        if let Some(name) = &node.alias {
            plan.name(name, scopes!("entity.other.alias.php"));
        }
    }
    fn walk_in_mixed_use_item_list(
        &self,
        node: &'ast MixedUseItemList<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.use_group(
            &node.namespace,
            node.namespace_separator,
            node.left_brace,
            node.right_brace,
        );
    }
    fn walk_in_typed_use_item_list(
        &self,
        node: &'ast TypedUseItemList<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.use_group(
            &node.namespace,
            node.namespace_separator,
            node.left_brace,
            node.right_brace,
        );
    }
    fn walk_in_method(&self, node: &'ast Method<'arena>, plan: &mut Collector<'source>) {
        let start = node
            .modifiers
            .first()
            .map_or(node.function.span().start.offset, |modifier| {
                modifier.span().start.offset
            });
        let end = if node.name.value == b"__construct" {
            node.body.span().start.offset
        } else {
            node.return_type_hint
                .as_ref()
                .map_or(node.parameter_list.right_parenthesis.end.offset, |hint| {
                    hint.span().end.offset
                })
        };
        plan.after_prefix(ByteRange { start, end }, scopes!("meta.function.php"));
        plan.name(
            &node.name,
            if node.name.value == b"__construct" {
                scopes!("support.function.constructor.php")
            } else {
                scopes!("entity.name.function.php")
            },
        );
        plan.return_type(node.return_type_hint.as_ref());
    }
    fn walk_in_arrow_function(
        &self,
        node: &'ast ArrowFunction<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.after_prefix(
            (node.r#fn.span().start.offset..node.arrow.end.offset).into(),
            scopes!("meta.function.closure.php"),
        );
        plan.name(&node.arrow, scopes!("punctuation.definition.arrow.php"));
        plan.return_type(node.return_type_hint.as_ref());
    }
    fn walk_in_closure(&self, node: &'ast Closure<'arena>, plan: &mut Collector<'source>) {
        let end = node
            .return_type_hint
            .as_ref()
            .map_or(node.parameter_list.right_parenthesis.end.offset, |hint| {
                hint.span().end.offset
            });
        plan.after_prefix(
            ByteRange {
                start: node.function.span().start.offset,
                end,
            },
            scopes!("meta.function.closure.php"),
        );
        plan.return_type(node.return_type_hint.as_ref());
    }
    fn walk_in_class(&self, node: &'ast Class<'arena>, plan: &mut Collector<'source>) {
        let start = node
            .modifiers
            .first()
            .map_or(node.class.span().start.offset, |modifier| {
                modifier.span().start.offset
            });
        plan.class(
            start,
            &node.name,
            node.left_brace,
            node.right_brace,
            ClassKind::Class,
        );
    }
    fn walk_in_interface(&self, node: &'ast Interface<'arena>, plan: &mut Collector<'source>) {
        plan.class(
            node.interface.span().start.offset,
            &node.name,
            node.left_brace,
            node.right_brace,
            ClassKind::Interface,
        );
    }
    fn walk_in_trait(&self, node: &'ast Trait<'arena>, plan: &mut Collector<'source>) {
        plan.class(
            node.r#trait.span().start.offset,
            &node.name,
            node.left_brace,
            node.right_brace,
            ClassKind::Trait,
        );
    }
    fn walk_in_enum(&self, node: &'ast Enum<'arena>, plan: &mut Collector<'source>) {
        plan.class(
            node.r#enum.span().start.offset,
            &node.name,
            node.left_brace,
            node.right_brace,
            ClassKind::Enum,
        );
        if let Some(hint) = &node.backing_type_hint {
            plan.name(&hint.colon, scopes!("keyword.operator.return-value.php"));
        }
    }
    fn walk_in_extends(&self, node: &'ast Extends<'arena>, plan: &mut Collector<'source>) {
        for name in node.types.iter() {
            plan.qualified(name, scopes!("entity.other.inherited-class.php"), true);
        }
    }
    fn walk_in_implements(&self, node: &'ast Implements<'arena>, plan: &mut Collector<'source>) {
        for name in node.types.iter() {
            plan.qualified(name, scopes!("entity.other.inherited-class.php"), true);
        }
    }
    fn walk_in_namespace(&self, node: &'ast Namespace<'arena>, plan: &mut Collector<'source>) {
        let end = match &node.body {
            NamespaceBody::Implicit(body) => body.terminator.span().start.offset,
            NamespaceBody::BraceDelimited(body) => body.right_brace.end.offset,
        };
        plan.layer(
            ByteRange {
                start: node.namespace.span().start.offset,
                end,
            },
            scopes!("meta.namespace.php"),
        );
        if let Some(name) = &node.name {
            plan.qualified(name, scopes!("entity.name.type.namespace.php"), false);
        }
    }
    fn walk_in_use(&self, node: &'ast Use<'arena>, plan: &mut Collector<'source>) {
        plan.layer(
            (node.r#use.span().start.offset..node.terminator.span().start.offset).into(),
            scopes!("meta.use.php"),
        );
    }
    fn walk_in_use_item(&self, node: &'ast UseItem<'arena>, plan: &mut Collector<'source>) {
        plan.class_name(&node.name);
    }
    fn walk_in_use_item_alias(
        &self,
        node: &'ast UseItemAlias<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.name(&node.r#as, scopes!("keyword.other.use-as.php"));
        plan.name(&node.identifier, scopes!("entity.other.alias.php"));
    }
    fn walk_in_union_hint(&self, node: &'ast UnionHint<'arena>, plan: &mut Collector<'source>) {
        plan.name(&node.pipe, scopes!("punctuation.separator.delimiter.php"));
    }
    fn walk_in_intersection_hint(
        &self,
        node: &'ast IntersectionHint<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.name(
            &node.ampersand,
            scopes!("punctuation.separator.delimiter.php"),
        );
    }
    fn walk_in_parenthesized_hint(
        &self,
        node: &'ast ParenthesizedHint<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.name(
            &node.left_parenthesis,
            scopes!("punctuation.definition.type.begin.bracket.round.php"),
        );
        plan.name(
            &node.right_parenthesis,
            scopes!("punctuation.definition.type.end.bracket.round.php"),
        );
    }
    fn walk_in_class_like_constant_item(
        &self,
        node: &'ast ClassLikeConstantItem<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.name(&node.name, scopes!("constant.other.php"));
    }
    fn walk_in_enum_case(&self, node: &'ast EnumCase<'arena>, plan: &mut Collector<'source>) {
        plan.name(
            &node.case,
            scopes!("storage.modifier.php", "storage.type.enum.case.php"),
        );
        match &node.item {
            EnumCaseItem::Unit(item) => plan.name(&item.name, scopes!("constant.enum.php")),
            EnumCaseItem::Backed(item) => plan.name(&item.name, scopes!("constant.enum.php")),
        }
    }
    fn walk_in_method_call(&self, node: &'ast MethodCall<'arena>, plan: &mut Collector<'source>) {
        plan.after_prefix(
            (node.arrow.start.offset..node.argument_list.right_parenthesis.end.offset).into(),
            scopes!("meta.method-call.php"),
        );
        if let ClassLikeMemberSelector::Identifier(name) = &node.method {
            plan.name(name, scopes!("entity.name.function.php"));
        }
        plan.arguments(&node.argument_list);
    }
    fn walk_in_null_safe_method_call(
        &self,
        node: &'ast NullSafeMethodCall<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.after_prefix(
            (node.question_mark_arrow.start.offset
                ..node.argument_list.right_parenthesis.end.offset)
                .into(),
            scopes!("meta.method-call.php"),
        );
        if let ClassLikeMemberSelector::Identifier(name) = &node.method {
            plan.name(name, scopes!("entity.name.function.php"));
        }
        plan.arguments(&node.argument_list);
    }
    fn walk_in_static_method_call(
        &self,
        node: &'ast StaticMethodCall<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.after_prefix(
            (node.double_colon.start.offset..node.argument_list.right_parenthesis.end.offset)
                .into(),
            scopes!("meta.method-call.static.php"),
        );
        if let Expression::Identifier(name) = node.class {
            plan.class_name(name);
        }
        if let ClassLikeMemberSelector::Identifier(name) = &node.method {
            plan.name(name, scopes!("entity.name.function.php"));
        }
        plan.arguments(&node.argument_list);
    }
    fn walk_in_property_access(
        &self,
        node: &'ast PropertyAccess<'arena>,
        plan: &mut Collector<'source>,
    ) {
        if let ClassLikeMemberSelector::Identifier(name) = &node.property {
            plan.name(name, scopes!("variable.other.property.php"));
        }
    }
    fn walk_in_null_safe_property_access(
        &self,
        node: &'ast NullSafePropertyAccess<'arena>,
        plan: &mut Collector<'source>,
    ) {
        if let ClassLikeMemberSelector::Identifier(name) = &node.property {
            plan.name(name, scopes!("variable.other.property.php"));
        }
    }
    fn walk_in_static_property_access(
        &self,
        node: &'ast StaticPropertyAccess<'arena>,
        plan: &mut Collector<'source>,
    ) {
        if let Expression::Identifier(name) = node.class {
            plan.class_name(name);
        }
        if let Variable::Direct(variable) = &node.property {
            plan.name(variable, scopes!("variable.other.class.php"));
        }
    }
    fn walk_out_binary(&self, node: &'ast Binary<'arena>, plan: &mut Collector<'source>) {
        if matches!(node.operator, BinaryOperator::Instanceof(_))
            && let Expression::Identifier(name) = node.rhs
        {
            plan.class_name(name);
        }
    }
    fn walk_in_class_constant_access(
        &self,
        node: &'ast ClassConstantAccess<'arena>,
        plan: &mut Collector<'source>,
    ) {
        if let Expression::Identifier(name) = node.class {
            plan.class_name(name);
        }
        if let ClassLikeConstantSelector::Identifier(name) = &node.constant {
            plan.name(
                name,
                if name.value.eq_ignore_ascii_case(b"class") {
                    scopes!("keyword.other.class.php")
                } else {
                    scopes!("constant.other.class.php")
                },
            );
        }
    }
    fn walk_in_instantiation(
        &self,
        node: &'ast Instantiation<'arena>,
        plan: &mut Collector<'source>,
    ) {
        if let Expression::Identifier(name) = node.class {
            plan.class_name(name);
        }
        if let Some(args) = &node.argument_list {
            // During recovery the parser can reuse the last argument's
            // final token as the missing right parenthesis.
            let close = args.right_parenthesis.start.offset;
            let end = args
                .arguments
                .last()
                .map_or(close, |arg| close.max(arg.span().end.offset));
            plan.after_prefix(
                (args.left_parenthesis.end.offset..end).into(),
                scopes!("meta.function-call.php"),
            );
            plan.arguments(args);
        }
    }
    fn walk_in_function(&self, node: &'ast Function<'arena>, plan: &mut Collector<'source>) {
        plan.after_prefix(
            ByteRange {
                start: node.function.span().start.offset,
                end: node
                    .return_type_hint
                    .as_ref()
                    .map_or(node.parameter_list.right_parenthesis.end.offset, |hint| {
                        hint.span().end.offset
                    }),
            },
            scopes!("meta.function.php"),
        );
        plan.name(&node.name, scopes!("entity.name.function.php"));
        plan.return_type(node.return_type_hint.as_ref());
    }
    fn walk_in_function_like_parameter_list(
        &self,
        node: &'ast FunctionLikeParameterList<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.layer(
            (node.left_parenthesis.end.offset..node.right_parenthesis.start.offset).into(),
            scopes!("meta.function.parameters.php"),
        );
        plan.name(
            &node.left_parenthesis,
            scopes!("punctuation.definition.parameters.begin.bracket.round.php"),
        );
        plan.name(
            &node.right_parenthesis,
            scopes!("punctuation.definition.parameters.end.bracket.round.php"),
        );
    }
    fn walk_in_function_like_parameter(
        &self,
        node: &'ast FunctionLikeParameter<'arena>,
        plan: &mut Collector<'source>,
    ) {
        let span = range(node.span());
        let end = node
            .default_value
            .as_ref()
            .map_or(node.variable.span().end.offset, |value| {
                value.span().end.offset
            });
        let scope = if !node.modifiers.is_empty() {
            scopes!("meta.function.parameter.promoted-property.php")
        } else if node.ellipsis.is_some() {
            scopes!("meta.function.parameter.variadic.php")
        } else if node.hint.is_some() {
            scopes!("meta.function.parameter.typehinted.php")
        } else {
            scopes!()
        };
        plan.layer(
            ByteRange {
                start: span.start,
                end,
            },
            scope,
        );
        if let Some(amp) = node.ampersand {
            plan.name(&amp, scopes!("storage.modifier.reference.php"));
        }
        if let Some(dots) = node.ellipsis {
            plan.name(&dots, scopes!("keyword.operator.variadic.php"));
        }
    }
    fn walk_in_hint(&self, node: &'ast Hint<'arena>, plan: &mut Collector<'source>) {
        match node {
            Hint::Identifier(name) => {
                let span = range(name.span());
                if plan
                    .exception_hint
                    .as_ref()
                    .is_some_and(|hint| hint.start <= span.start && span.end <= hint.end)
                {
                    plan.qualified(name, scopes!("support.class.exception.php"), true);
                } else {
                    plan.class_name(name);
                }
            }
            Hint::Self_(name) | Hint::Parent(name) | Hint::Static(name) => {
                plan.name(name, scopes!("storage.type.php"))
            }
            Hint::Nullable(node) => plan.nullable(node),
            Hint::Union(_) | Hint::Intersection(_) | Hint::Parenthesized(_) => {}
            _ => plan.name(node, scopes!("keyword.other.type.php")),
        }
    }
    fn walk_in_function_call(
        &self,
        node: &'ast FunctionCall<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.node(
            node,
            if matches!(node.function, Expression::Variable(_)) {
                scopes!("meta.function-call.invoke.php")
            } else {
                scopes!("meta.function-call.php")
            },
        );
        if let Expression::Identifier(name) = node.function {
            plan.function_name(name);
        }
        plan.arguments(&node.argument_list);
    }
    fn walk_in_named_argument(
        &self,
        node: &'ast NamedArgument<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.name(&node.name, scopes!("entity.name.variable.parameter.php"));
    }
    fn walk_in_literal_string(
        &self,
        node: &'ast LiteralString<'arena>,
        plan: &mut Collector<'source>,
    ) {
        let span = range(node.span());
        plan.string(span);
        plan.escapes(
            span,
            if node.raw.first() == Some(&b'\'') {
                super::strings::Quote::Single
            } else {
                super::strings::Quote::Double
            },
        );
    }
    fn walk_in_composite_string(
        &self,
        node: &'ast CompositeString<'arena>,
        plan: &mut Collector<'source>,
    ) {
        let quote = match node {
            CompositeString::Document(node) => {
                if matches!(node.kind, mago_syntax::cst::DocumentKind::Nowdoc) {
                    super::strings::Quote::None
                } else {
                    super::strings::Quote::Double
                }
            }
            CompositeString::ShellExecute(_) => super::strings::Quote::Shell,
            CompositeString::Interpolated(_) => super::strings::Quote::Double,
        };
        plan.quotes.push(quote);
        if !matches!(node, CompositeString::Document(_)) {
            plan.string(range(node.span()));
        }
    }
    fn walk_out_composite_string(
        &self,
        _: &'ast CompositeString<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.quotes.pop();
    }
    fn walk_in_literal_string_part(
        &self,
        node: &'ast LiteralStringPart<'arena>,
        plan: &mut Collector<'source>,
    ) {
        let quote = plan
            .quotes
            .last()
            .copied()
            .unwrap_or(super::strings::Quote::None);
        plan.escapes(range(node.span()), quote);
    }
    fn walk_in_braced_expression_string_part(
        &self,
        node: &'ast BracedExpressionStringPart<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.name(
            &node.left_brace,
            scopes!("punctuation.definition.variable.php"),
        );
        plan.name(
            &node.right_brace,
            scopes!("punctuation.definition.variable.php"),
        );
    }
    fn walk_in_document_string(
        &self,
        node: &'ast DocumentString<'arena>,
        plan: &mut Collector<'source>,
    ) {
        plan.document_string(node);
    }
}

impl Collector<'_> {
    fn class(
        &mut self,
        start: u32,
        name: &LocalIdentifier<'_>,
        left: mago_span::Span,
        right: mago_span::Span,
        kind: ClassKind,
    ) {
        let (outer, body, entity, begin, end) = kind.scopes();
        // Both the declaration and its body follow optional attributes.
        // The body also follows the extends and implements clauses.
        self.after_prefix((left.end.offset..right.start.offset).into(), body);
        self.after_prefix(
            ByteRange {
                start,
                end: right.end.offset,
            },
            outer,
        );
        self.name(name, entity);
        self.name(&left, begin);
        self.name(&right, end);
    }
    fn qualified(&mut self, node: &impl HasSpan, terminal: super::Scopes, namespace: bool) {
        let r = range(node.span());
        let text = &self.source[r.start as usize..r.end as usize];
        self.name(node, scopes!());
        let last = text.rfind('\\').filter(|_| namespace);
        if let Some(slash) = last {
            self.layer(
                (r.start..r.start + slash as u32 + 1).into(),
                scopes!("support.other.namespace.php"),
            );
        } else {
            self.layer(r, terminal);
        }
        for (offset, _) in text.match_indices('\\') {
            self.layer(
                (r.start + offset as u32..r.start + offset as u32 + 1).into(),
                scopes!("punctuation.separator.inheritance.php"),
            );
        }
        if let Some(slash) = last {
            self.layer((r.start + slash as u32 + 1..r.end).into(), terminal);
        }
    }
    fn return_type(&mut self, hint: Option<&FunctionLikeReturnTypeHint<'_>>) {
        if let Some(hint) = hint {
            self.name(&hint.colon, scopes!("keyword.operator.return-value.php"));
        }
    }
    fn arguments(&mut self, args: &ArgumentList<'_>) {
        self.argument_delimiters(args.left_parenthesis, args.right_parenthesis);
    }
    fn argument_delimiters(&mut self, left: mago_span::Span, right: mago_span::Span) {
        self.name(
            &left,
            scopes!("punctuation.definition.arguments.begin.bracket.round.php"),
        );
        self.name(
            &right,
            scopes!("punctuation.definition.arguments.end.bracket.round.php"),
        );
    }
    fn nullable(&mut self, node: &NullableHint<'_>) {
        self.name(
            &node.question_mark,
            scopes!("keyword.operator.nullable-type.php"),
        );
    }
    fn class_name(&mut self, node: &impl HasSpan) {
        let r = range(node.span());
        let text = &self.source.as_bytes()[r.start as usize..r.end as usize];
        let scope = super::builtins::class(text.strip_prefix(b"\\").unwrap_or(text))
            .unwrap_or(scopes!("support.class.php"));
        self.qualified(node, scope, true);
    }
    fn function_name(&mut self, node: &impl HasSpan) {
        let r = range(node.span());
        let text = &self.source.as_bytes()[r.start as usize..r.end as usize];
        let scope = super::builtins::function(text.strip_prefix(b"\\").unwrap_or(text))
            .unwrap_or(scopes!("entity.name.function.php"));
        self.qualified(node, scope, true);
    }
    fn use_group(
        &mut self,
        namespace: &Identifier<'_>,
        separator: mago_span::Span,
        left: mago_span::Span,
        right: mago_span::Span,
    ) {
        self.qualified(namespace, scopes!("support.other.namespace.php"), false);
        self.layer(
            range(separator),
            scopes!(
                "support.other.namespace.php",
                "punctuation.separator.inheritance.php"
            ),
        );
        self.use_braces(left, right);
    }
    fn use_braces(&mut self, left: mago_span::Span, right: mago_span::Span) {
        self.name(
            &left,
            scopes!("punctuation.definition.use.begin.bracket.curly.php"),
        );
        self.name(
            &right,
            scopes!("punctuation.definition.use.end.bracket.curly.php"),
        );
    }
}

enum ClassKind {
    Class,
    Interface,
    Trait,
    Enum,
}
impl ClassKind {
    fn scopes(
        self,
    ) -> (
        super::Scopes,
        super::Scopes,
        super::Scopes,
        super::Scopes,
        super::Scopes,
    ) {
        match self {
            Self::Class => (
                scopes!("meta.class.php"),
                scopes!("meta.class.body.php"),
                scopes!("entity.name.type.class.php"),
                scopes!("punctuation.definition.class.begin.bracket.curly.php"),
                scopes!("punctuation.definition.class.end.bracket.curly.php"),
            ),
            Self::Interface => (
                scopes!("meta.interface.php"),
                scopes!("meta.interface.body.php"),
                scopes!("entity.name.type.interface.php"),
                scopes!("punctuation.definition.interface.begin.bracket.curly.php"),
                scopes!("punctuation.definition.interface.end.bracket.curly.php"),
            ),
            Self::Trait => (
                scopes!("meta.trait.php"),
                scopes!("meta.trait.body.php"),
                scopes!("entity.name.type.trait.php"),
                scopes!("punctuation.definition.trait.begin.bracket.curly.php"),
                scopes!("punctuation.definition.trait.end.bracket.curly.php"),
            ),
            Self::Enum => (
                scopes!("meta.enum.php"),
                scopes!("meta.enum.body.php"),
                scopes!("entity.name.type.enum.php"),
                scopes!("punctuation.definition.enum.begin.bracket.curly.php"),
                scopes!("punctuation.definition.enum.end.bracket.curly.php"),
            ),
        }
    }
}
