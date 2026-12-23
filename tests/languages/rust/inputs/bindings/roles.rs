//! Representative Rust 2024 declarations, scopes, patterns, and use sites.
#![allow(dead_code, unused_variables, unused_mut)]

pub mod model {
    pub const LIMIT: usize = 4;
    pub static mut COUNTER: usize = 0;

    pub struct Record<T, const N: usize> {
        pub value: T,
        pub count: usize,
    }

    pub enum Outcome<T> {
        Ready(T),
        Empty,
        Fault { code: u8 },
    }

    pub union Word {
        pub unsigned: u32,
        pub signed: i32,
    }

    pub trait Transform<T> {
        type Output;
        const ENABLED: bool;
        fn transform(&mut self, input: T) -> Self::Output;
    }

    impl<T, const N: usize> Record<T, N> {
        pub fn new(value: T) -> Self {
            Self { value, count: N }
        }

        pub fn inspect(&self) -> &T {
            &self.value
        }

        pub fn replace(&mut self, value: T) {
            self.value = value;
            self.count += 1;
        }
    }

    impl Transform<u8> for Record<u8, 4> {
        type Output = u8;
        const ENABLED: bool = true;

        fn transform(&mut self, input: u8) -> Self::Output {
            self.replace(input);
            self.value
        }
    }
}

use model::{Outcome as ResultKind, Record};
type ByteRecord = Record<u8, 4>;
type Callback = fn(u8) -> u8;

const OFFSET: u8 = 1;
static IMMUTABLE: u8 = 2;

fn increment(value: u8) -> u8 {
    value + OFFSET
}

unsafe fn read_raw(pointer: *const u8) -> u8 {
    unsafe { *pointer }
}

async fn asynchronous(value: u8) -> u8 {
    value
}

fn borrow<'a, T>(value: &'a mut T) -> &'a T {
    value
}

fn apply<F: Fn(u8) -> u8>(callback: F, value: u8) -> u8 {
    callback(value)
}

fn references(mut value: u8, reference: &mut u8, callback: Callback) {
    let function_reference = increment;
    let function_pointer: fn(u8) -> u8 = increment;
    let closure = |input: u8| input + value;
    let function_result = function_reference(value);
    let pointer_result = function_pointer(value);
    let closure_result = closure(value);
    let parameter_result = callback(value);
    let mutable_reference = reference;
    *mutable_reference = function_result;

    let mut record: ByteRecord = Record::new(value);
    record.replace(value);
    let property_reference = record.value;
    let method_reference = Record::<u8, 4>::replace;
    let Record { value: field_value, count } = record;
    let Record { value, count: field_count } = Record::new(field_value);
    let rebuilt = Record::<u8, 4> { value, count };

    let r#type = 1u8;
    let café = r#type;
    let shadow = café;
    {
        let shadow = 3;
        let nested = shadow;
    }
    let after_shadow = shadow;

    'search: loop {
        if value == 0 {
            break 'search;
        }
        value -= 1;
        continue 'search;
    }

    match ResultKind::Ready(value) {
        ResultKind::Ready(binding) if binding > 0 => {
            let success = binding;
        }
        ResultKind::Fault { code } => {
            let status = code;
        }
        _ => {}
    }

    if let ResultKind::Ready(binding) = ResultKind::Ready(value)
        && binding > 0
    {
        let selected = binding;
    } else {
        let selected = 0;
    }
}

#[deprecated(note = "use increment")]
pub fn old_function(value: u8) -> u8 {
    increment(value)
}

fn deprecated_reference() {
    let value = old_function(IMMUTABLE);
    let truth = true;
    let character = '\n';
    let byte = b'\x41';
    let escaped = "café\n\u{1f980}";
    let raw = r#"plain \n literal"#;
    let bytes = b"byte\x20string";
    let c_string = c"text\0tail";
}
