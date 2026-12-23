#![tool::setting(path::VALUE, simple)]

#[external::marker(path::VALUE, simple, nested(path::VALUE))]
fn item() {}
