macro_rules! capture {
    ($value:expr, $Type:ty, $crate:path) => { ($value, None::<$Type>) };
}
fn inspect(input: Option<u8>, pair: (u8, u8)) {
    let Some(value) = input else { return; };
    let Packet { payload: data, count } = packet;
    let [first, rest @ ..] = data;
    let total = combine(value, nested(pair.0), (first, rest));
    packet.send::<Vec<u8>>(value);
    let event = Event::Ready(value);
    let result = Ok(value);
    let formatted = format!("value {value}");
    capture!(value, u8, network);
    'search: loop {
        if total > 0 && first != 1 { break 'search; }
        continue 'search;
    }
    let ordered = pair.len() < data.len();
    let grouped = (value) < count;
    match event { Event::Ready(found) => found, Event::Empty => 0 };
}
