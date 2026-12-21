use super::{Scopes, lexical, scopes};

#[derive(Clone, Copy)]
pub(super) enum NameRole {
    Package,
    Import,
    Type,
    Parameter,
    Receiver,
    Function,
    Call,
    Assignment,
    Constant,
    Property,
    Label,
}

impl NameRole {
    pub(super) fn scopes(self, name: &str) -> Scopes {
        match self {
            Self::Package => scopes!("entity.name.type.package.go"),
            Self::Import => scopes!("variable.other.import.go"),
            Self::Type => match lexical::identifier(name) {
                id if id == scopes!("variable.other.go") => scopes!("entity.name.type.go"),
                scopes => scopes,
            },
            Self::Parameter | Self::Receiver => scopes!("variable.parameter.go"),
            Self::Function => scopes!("entity.name.function.go"),
            Self::Call => scopes!("entity.name.function.support.go"),
            Self::Assignment => scopes!("variable.other.assignment.go"),
            Self::Constant => scopes!("variable.other.constant.go"),
            Self::Property => scopes!("variable.other.property.go"),
            Self::Label => scopes!("variable.other.label.go"),
        }
    }
}
