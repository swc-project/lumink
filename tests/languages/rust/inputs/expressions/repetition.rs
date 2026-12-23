macro_rules! rows {
    ($($name:ident => $value:expr),+ $(,)?) => {
        [$( (stringify!($name), $value) ),+]
    };
}

const STATUS: [(&str, i32); 2] = rows!(ok => 0, failed => -1);
