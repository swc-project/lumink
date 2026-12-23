//! A self-contained packet decoder and bounded queue, authored independently
//! of the adapter's implementation and expected token classifications.
#![allow(dead_code)]

pub enum DecodeError {
    Truncated { offset: usize },
    UnsupportedVersion(u8),
    InvalidKind(u8),
    Oversized { declared: usize, available: usize },
}

pub enum Kind {
    Data,
    Acknowledgement,
    Heartbeat,
}

pub struct Header {
    pub kind: Kind,
    pub sequence: u16,
    pub length: usize,
}

pub struct Packet<'a> {
    pub header: Header,
    pub payload: &'a [u8],
}

pub enum Decoded<'a> {
    Packet(Packet<'a>),
    Error(DecodeError),
}

struct Cursor<'a> {
    bytes: &'a [u8],
    position: usize,
    end: usize,
}

enum ByteResult {
    Value(u8),
    End,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8], end: usize) -> Self {
        Self { bytes, position: 0, end }
    }

    fn take(&mut self) -> ByteResult {
        if self.position >= self.end {
            return ByteResult::End;
        }
        let value = self.bytes[self.position];
        self.position += 1;
        ByteResult::Value(value)
    }

    fn offset(&self) -> usize {
        self.position
    }
}

pub fn decode(bytes: &[u8], available: usize) -> Decoded<'_> {
    let mut cursor = Cursor::new(bytes, available);
    let version = match cursor.take() {
        ByteResult::Value(value) => value,
        ByteResult::End => {
            return Decoded::Error(DecodeError::Truncated { offset: cursor.offset() });
        }
    };
    if version != 1 {
        return Decoded::Error(DecodeError::UnsupportedVersion(version));
    }

    let tag = match cursor.take() {
        ByteResult::Value(value) => value,
        ByteResult::End => {
            return Decoded::Error(DecodeError::Truncated { offset: cursor.offset() });
        }
    };
    let kind = match tag {
        0 => Kind::Data,
        1 => Kind::Acknowledgement,
        2 => Kind::Heartbeat,
        other => return Decoded::Error(DecodeError::InvalidKind(other)),
    };

    let high = match cursor.take() {
        ByteResult::Value(value) => value as u16,
        ByteResult::End => {
            return Decoded::Error(DecodeError::Truncated { offset: cursor.offset() });
        }
    };
    let low = match cursor.take() {
        ByteResult::Value(value) => value as u16,
        ByteResult::End => {
            return Decoded::Error(DecodeError::Truncated { offset: cursor.offset() });
        }
    };
    let sequence = (high << 8) | low;
    let declared = match cursor.take() {
        ByteResult::Value(value) => value as usize,
        ByteResult::End => {
            return Decoded::Error(DecodeError::Truncated { offset: cursor.offset() });
        }
    };
    let offset = cursor.offset();
    let remaining = available - offset;
    if declared > remaining {
        return Decoded::Error(DecodeError::Oversized { declared, available: remaining });
    }
    let payload = &bytes[offset..offset + declared];
    Decoded::Packet(Packet {
        header: Header { kind, sequence, length: declared },
        payload,
    })
}

pub struct Queue<T, const CAPACITY: usize> {
    slots: [T; CAPACITY],
    head: usize,
    count: usize,
}

impl<T, const CAPACITY: usize> Queue<T, CAPACITY> {
    pub fn from_slots(slots: [T; CAPACITY]) -> Self {
        Self { slots, head: 0, count: 0 }
    }

    pub fn capacity(&self) -> usize {
        CAPACITY
    }

    pub fn push(&mut self, item: T) -> bool {
        if self.count == CAPACITY {
            return false;
        }
        let index = (self.head + self.count) % CAPACITY;
        self.slots[index] = item;
        self.count += 1;
        true
    }

    pub fn front(&self) -> &T {
        &self.slots[self.head]
    }

    pub fn discard(&mut self) -> bool {
        if self.count == 0 {
            return false;
        }
        self.head = (self.head + 1) % CAPACITY;
        self.count -= 1;
        true
    }

    pub fn visit<F: FnMut(&T)>(&self, mut visitor: F) {
        let mut position = 0;
        while position < self.count {
            let index = (self.head + position) % CAPACITY;
            visitor(&self.slots[index]);
            position += 1;
        }
    }
}

pub fn inspect_packet(packet: &Packet<'_>) -> usize {
    let Header { kind, sequence, length } = &packet.header;
    match kind {
        Kind::Data => *length,
        Kind::Acknowledgement => *sequence as usize,
        Kind::Heartbeat => 0,
    }
}
