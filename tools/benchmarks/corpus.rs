#[derive(Clone, Copy)]
pub struct Sample {
    pub language: &'static str,
    pub size: &'static str,
    pub source: &'static str,
}

pub fn samples() -> impl Iterator<Item = Sample> {
    include!(concat!(env!("OUT_DIR"), "/inputs.rs")).into_iter()
}
