//! Shopify/theme-tools, packages/liquid-tm-grammar/base-syntax.yml (d27643af)
//! and liquid/objects.yml. Keep the HTML host's enclosing scopes.

use super::{Block, Liquid, Part, Scopes};

pub(super) fn vscode(_: Liquid, part: Part<'_>) -> Scopes {
    use Part::*;
    match part {
        Html(f) => f.vscode(),
        Object => &["meta.object.liquid"],
        Tag | BlockTag(Block::Doc, _) => &["meta.tag.liquid"],
        Begin => &["punctuation.definition.tag.begin.liquid"],
        End => &["punctuation.definition.tag.end.liquid"],
        Statement("if" | "elsif" | "unless") => &["meta.entity.tag.conditional.liquid"],
        Statement("case" | "when") => &["meta.entity.tag.case.liquid"],
        Statement("for") => &["meta.entity.tag.for.liquid"],
        Statement("tablerow") => &["meta.entity.tag.tablerow.liquid"],
        Statement("render") => &["meta.entity.tag.render.liquid"],
        Statement("paginate") => &["meta.entity.tag.paginate.liquid"],
        Statement("liquid") => &["meta.entity.tag.liquid.liquid"],
        Statement(
            "" | "endif" | "endunless" | "endcase" | "else" | "endfor" | "endtablerow"
            | "endpaginate" | "break" | "continue" | "capture" | "endcapture" | "form" | "endform",
        ) => &[],
        Statement(_) => &["meta.entity.tag.liquid"],
        TagName("if" | "elsif" | "unless" | "endif" | "endunless") => {
            &["keyword.control.conditional.liquid"]
        }
        TagName("case" | "when" | "endcase") => &["keyword.control.case.liquid"],
        TagName("for") => &["keyword.control.for.liquid"],
        TagName("tablerow") => &["keyword.control.tablerow.liquid"],
        TagName("paginate") => &["keyword.control.paginate.liquid"],
        TagName("liquid") => &["keyword.control.liquid.liquid"],
        TagName("render") => &["entity.name.tag.render.liquid"],
        TagName("endfor" | "endtablerow" | "endpaginate") => &["keyword.control.loop.liquid"],
        TagName("else" | "break" | "continue" | "capture" | "endcapture" | "form" | "endform")
        | With
        | For => &["keyword.control.other.liquid"],
        TagName(_) | BlockName(Block::Raw) => &["entity.name.tag.liquid"],
        Comment => &["comment.block.liquid"],
        CommentText => &["comment.line.number-sign.liquid"],
        Section(Block::Raw) => &["meta.entity.tag.raw.liquid"],
        Body(Block::Raw) => &["string.unquoted.liquid"],
        Section(Block::Doc) => &["meta.block.doc.liquid"],
        BlockName(Block::Doc) => &["entity.name.tag.doc.liquid"],
        Body(Block::Doc) => &["comment.block.documentation.liquid"],
        Annotation => &["storage.type.class.liquid"],
        DocType => &["entity.name.type.instance.liquid"],
        DocDescription => &["string.quoted.single.liquid"],
        Example => &["meta.embedded.block.liquid"],
        Section(Block::Style) => &["meta.block.style.liquid"],
        BlockTag(Block::Style, false) => &["meta.tag.metadata.style.start.liquid"],
        BlockTag(Block::Style, true) => &["meta.tag.metadata.style.end.liquid"],
        BlockName(Block::Style) => &["entity.name.tag.style.liquid"],
        Body(Block::Style) => &["meta.embedded.block.css"],
        Section(Block::Script) => &["meta.block.javascript.liquid"],
        BlockTag(Block::Script, false) => &["meta.tag.metadata.javascript.start.liquid"],
        BlockTag(Block::Script, true) => &["meta.tag.metadata.javascript.end.liquid"],
        BlockName(Block::Script) => &["entity.name.tag.javascript.liquid"],
        Body(Block::Script) => &["meta.embedded.block.js"],
        Section(Block::Schema) => &["meta.block.schema.liquid"],
        BlockTag(Block::Schema, false) => &["meta.tag.metadata.schema.start.liquid"],
        BlockTag(Block::Schema, true) => &["meta.tag.metadata.schema.end.liquid"],
        BlockName(Block::Schema) => &["entity.name.tag.schema.liquid"],
        Body(Block::Schema) => &["meta.embedded.block.json"],
        Compare | Logical => &["keyword.operator.expression.liquid"],
        In | Modifier | By | Reversed => &["keyword.control.liquid"],
        Filter => &["support.function.liquid"],
        NamedArgument => &["entity.other.attribute-name.liquid"],
        Member => &["variable.other.member.liquid"],
        Variable(word) | Parameter(word) if global(word) => &["variable.language.liquid"],
        Parameter(_) => &["variable.parameter.liquid"],
        Variable(_) | DocParam => &["variable.other.liquid"],
        Number => &["constant.numeric.liquid"],
        Boolean | Constant => &["constant.language.liquid"],
        String(b'\'') => &["string.quoted.single.liquid"],
        String(_) => &["string.quoted.double.liquid"],
        Group(b'[') => &["meta.brackets.liquid"],
        Group(_) => &["meta.range.liquid"],
        Bracket(b'[') => &["punctuation.section.brackets.begin.liquid"],
        Bracket(b']') => &["punctuation.section.brackets.end.liquid"],
        Bracket(b'(') => &["punctuation.section.parens.begin.liquid"],
        Bracket(_) => &["punctuation.section.parens.end.liquid"],
        Range => &["punctuation.range.liquid"],
        Lookup => &["punctuation.accessor.liquid"],
        BareMarker
        | Call
        | Key
        | InlineComment
        | Identifier
        | Comma
        | Colon
        | Pipe
        | Operator
        | BlockTag(Block::Raw, _) => &[],
    }
}

fn global(word: &str) -> bool {
    matches!(
        word,
        "additional_checkout_buttons"
            | "address"
            | "all_country_option_tags"
            | "all_products"
            | "article"
            | "articles"
            | "block"
            | "blog"
            | "blogs"
            | "canonical_url"
            | "cart"
            | "checkout"
            | "collection"
            | "collections"
            | "comment"
            | "content_for_additional_checkout_buttons"
            | "content_for_header"
            | "content_for_index"
            | "content_for_layout"
            | "country_option_tags"
            | "currency"
            | "current_page"
            | "current_tags"
            | "customer"
            | "customer_address"
            | "discount_allocation"
            | "discount_application"
            | "external_video"
            | "font"
            | "forloop"
            | "form"
            | "fulfillment"
            | "gift_card"
            | "handle"
            | "image"
            | "images"
            | "line_item"
            | "link"
            | "linklist"
            | "linklists"
            | "location"
            | "localization"
            | "metafield"
            | "model"
            | "model_source"
            | "order"
            | "page"
            | "page_description"
            | "page_image"
            | "page_title"
            | "pages"
            | "paginate"
            | "part"
            | "policy"
            | "powered_by_link"
            | "predictive_search"
            | "product"
            | "product_option"
            | "product_variant"
            | "recommendations"
            | "request"
            | "routes"
            | "script"
            | "scripts"
            | "search"
            | "section"
            | "selling_plan"
            | "selling_plan_allocation"
            | "selling_plan_group"
            | "settings"
            | "shipping_method"
            | "shop"
            | "shop_locale"
            | "store_availability"
            | "tablerow"
            | "tax_line"
            | "template"
            | "theme"
            | "transaction"
            | "unit_price_measurement"
            | "variant"
            | "video"
            | "video_source"
    )
}
