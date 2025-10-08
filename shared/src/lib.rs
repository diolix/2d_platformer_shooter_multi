pub const GAME_START_MSG: u8 = 1;

pub trait CustomSerialisation<T> {
    fn serialise(&self) -> Vec<u8>;
    fn deserialize(val: Vec<u8>) -> T;
}
