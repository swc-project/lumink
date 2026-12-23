unsafe extern "C" {
    fn log(level: i32, format: *const u8, ...);
    fn abort() -> !;
}
