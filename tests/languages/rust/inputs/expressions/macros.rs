//! Local declarative macro expansion, attributes, and higher ranked lifetimes.
#![allow(dead_code, unused_variables)]

macro_rules! identity {
    ($value:expr) => { $value };
}

macro_rules! define_function {
    ($name:ident) => {
        pub fn $name(value: u32) -> u32 {
            value + 1
        }
    };
}

macro_rules! borrow_type {
    ($lifetime:lifetime, $ty:ty) => { &$lifetime $ty };
}

define_function!(generated);

#[repr(C)]
pub struct Packet {
    pub length: usize,
    pub flag: bool,
}

#[cfg(test)]
fn macro_references<'a>(input: &'a Packet) {
    let local = identity!(input);
    let result = generated(1);
    let borrowed: borrow_type!('a, Packet) = local;
    let Packet { length, flag: enabled } = *input;
    let packet = Packet { length, flag: enabled };
    let field = packet.length;
    unknown_macro!(opaque payload tokens);
}

fn higher_ranked<F>(callback: F)
where
    F: for<'item> Fn(&'item u8) -> &'item u8,
{
    let mut value = 1;
    let reference = &mut value;
    let dereferenced = *reference;
}

#[custom::marker(argument = "value", nested(path::VALUE))]
fn unresolved_attribute() {
    let unresolved = external::Unknown;
    external::function(unresolved);
}
