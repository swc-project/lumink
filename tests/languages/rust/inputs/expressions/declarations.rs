pub mod network {}
extern crate alloc;
use network::{Packet as WirePacket, self};

#[derive(Clone, Debug)]
pub struct Packet<'a, T, const N: usize> {
    pub payload: &'a [T; N],
}
pub enum Event<T> { Ready(T), Empty }
pub trait Decode<'a> {
    type Output;
    const ENABLED: bool;
    fn decode(input: &'a [u8]) -> Self::Output;
}
impl<'a, T, const N: usize> Packet<'a, T, N> {
    pub fn new(payload: &'a [T; N]) -> Self { Self { payload } }
    pub fn map<F: FnMut(&T) -> u8>(&self, visitor: F) -> Vec<u8> {
        Vec::new()
    }
}
type Handler = fn(u8) -> Result<u8, ()>;
const LIMIT: usize = 12;
static mut COUNTER: usize = 0;
fn small<const N: usize>() -> SmallVec<[u8; 1]> { SmallVec::new() }
