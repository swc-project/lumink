async fn read() -> Option<u8> {
    let next = async { Some(1) };
    let value = next.await?;
    Some(value + 1)
}
