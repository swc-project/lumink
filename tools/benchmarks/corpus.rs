#[derive(Clone, Copy)]
pub struct Sample<'a> {
    pub language: &'a str,
    pub size: &'static str,
    pub source: &'a str,
}

pub fn samples() -> impl Iterator<Item = Sample<'static>> {
    include!(concat!(env!("OUT_DIR"), "/inputs.rs")).into_iter()
}
