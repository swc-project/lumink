//! angular/vscode-ng-language-service 20.2.2 injects template-tag.json,
//! template.json, template-blocks.json and let-declaration.json into HTML.
//! Bindings and interpolation contain expression.ng, control heads have
//! their own parent, and the nested expression leaves use TypeScript names.

use super::{AngularHtml, Binding, Part, Scopes};

pub(super) fn vscode(_: AngularHtml, part: Part<'_>) -> Scopes {
    match part {
        // Angular's expression grammar classifies the callee directly under
        // expression.ng, without the TypeScript call container.
        Part::Html(token) => match token.vscode() {
            ["meta.function-call.ts", leaf @ ..] => leaf,
            scopes => scopes,
        },
        Part::Component => &["entity.name.tag.html"],
        Part::Binding(Binding::Property) => &["meta.ng-binding.property.html"],
        Part::Binding(Binding::Event) => &["meta.ng-binding.event.html"],
        Part::Binding(Binding::TwoWay) => &["meta.ng-binding.two-way.html"],
        Part::Binding(Binding::Structural) => &["meta.ng-binding.template.html"],
        Part::Key(Binding::Property) => &[
            "entity.other.attribute-name.html",
            "entity.other.ng-binding-name.property.html",
        ],
        Part::Key(Binding::Event) => &[
            "entity.other.attribute-name.html",
            "entity.other.ng-binding-name.event.html",
        ],
        Part::Key(Binding::TwoWay) => &[
            "entity.other.attribute-name.html",
            "entity.other.ng-binding-name.two-way.html",
        ],
        Part::Key(Binding::Structural) => &[
            "entity.other.attribute-name.html",
            "entity.other.ng-binding-name.template.html",
        ],
        Part::KeyBegin => &["punctuation.definition.ng-binding-name.begin.html"],
        Part::KeyEnd => &["punctuation.definition.ng-binding-name.end.html"],
        Part::KeyName(name) => key_name(name),
        Part::KeyDot => &["punctuation.accessor.html"],
        Part::Equals => &["punctuation.separator.key-value.html"],
        Part::QuoteBegin => &[
            "string.quoted.html",
            "punctuation.definition.string.begin.html",
        ],
        Part::QuoteEnd => &[
            "string.quoted.html",
            "punctuation.definition.string.end.html",
        ],
        Part::Interpolation | Part::Property | Part::Arguments => &[],
        Part::Expression => &["expression.ng"],
        Part::Pipe => &["keyword.operator.logical.ts"],
        Part::PipeName => &["entity.name.function.pipe.ng"],
        Part::Array => &["meta.array.literal.ts"],
        Part::ObjectBrace | Part::Colon => &[],
        Part::Conditional => &["keyword.operator.ternary.ts"],
        Part::Optional => &["punctuation.accessor.ts"],
        Part::MemberObject => &["variable.other.object.property.ts"],
        Part::Boolean(true) => &["constant.language.boolean.true.ts"],
        Part::Boolean(false) => &["constant.language.boolean.false.ts"],
        Part::Identifier => &["variable.other.readwrite.ts"],
        Part::Contextual("let") => &["storage.type.ts"],
        Part::Contextual("as") => &["storage.type.as.ts"],
        Part::Contextual("of") => &["keyword.operator.expression.of.ts"],
        Part::Contextual("then") => &["keyword.control.then.ts"],
        Part::Contextual("else") => &["keyword.control.else.ts"],
        Part::Contextual(_) => &["variable.other.readwrite.ts"],
        Part::Block => &["control.block.ng"],
        Part::Transition => &["keyword.control.block.transition.ng"],
        Part::BlockKind => &["keyword.control.block.kind.ng"],
        Part::Control => &[],
        Part::Round => &["meta.brace.round.ts"],
        Part::Header => &["control.block.expression.ng"],
        Part::Brace => &["punctuation.definition.block.ts"],
        Part::Body => &["control.block.body.ng"],
        Part::Declaration => &["meta.definition.variable.ng"],
        Part::LetTransition | Part::LetKeyword | Part::Let => &["storage.type.ng"],
        Part::Local => &["variable.other.constant.ng"],
        Part::Assignment => &["keyword.operator.assignment.ng"],
        Part::Initializer => &["meta.definition.variable.initializer.ng"],
        Part::Terminator => &["punctuation.terminator.statement.ng"],
        Part::Of => &["keyword.operator.expression.of.ng"],
        Part::Track => &["keyword.control.track.ng"],
    }
}

// TextMate interpolates the binding name into the leaf scope. Keep static
// leaves for common DOM and Angular bindings. Component-defined keys still
// retain the enclosing attribute name and binding-kind scopes.
fn key_name(name: &str) -> Scopes {
    macro_rules! names {
        ($($key:literal),+ $(,)?) => {
            match name {
                $($key => &[concat!("entity.other.ng-binding-name.", $key, ".html")],)+
                _ => &[],
            }
        }
    }
    names! {
        "ngIf", "ngIfThen", "ngIfElse", "ngFor", "ngForOf", "ngForTrackBy", "ngClass",
        "ngStyle", "ngSwitch", "ngSwitchCase", "ngSwitchDefault", "ngTemplateOutlet",
        "ngTemplateOutletContext", "ngComponentOutlet", "ngModel", "ngModelChange",
        "ngModelOptions", "ngSubmit", "ngValue", "formControl", "formGroup",
        "formControlName", "formGroupName", "routerLink", "routerLinkActive", "queryParams",
        "fragment", "id", "title", "type", "name", "value", "href", "src", "alt", "style",
        "class", "className", "innerHTML", "textContent", "hidden", "disabled", "required",
        "checked", "selected", "readOnly", "multiple", "placeholder", "min", "max",
        "attr.aria-label", "attr.aria-hidden", "attr.role", "attr.title", "attr.disabled",
        "attr.colspan", "attr.id", "class.active", "class.selected", "class.disabled",
        "style.color", "style.backgroundColor", "style.width.px", "style.height.px", "click",
        "dblclick", "focus", "blur", "input", "change", "submit", "keydown", "keyup",
        "keydown.enter", "keyup.enter", "keydown.escape", "mousedown", "mouseup", "mouseover",
        "mouseenter", "mouseleave", "scroll", "load", "error", "select", "reset",
    }
}
