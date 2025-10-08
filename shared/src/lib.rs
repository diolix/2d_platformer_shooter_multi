#[derive(Debug, PartialEq, Eq)]
pub enum NetworkMessageType {
    GameStart,
    Input,
}

pub trait CustomSerialisation<T> {
    fn serialise(&self) -> Vec<u8>;
    fn deserialize(val: Vec<u8>) -> T;
}

impl CustomSerialisation<NetworkMessageType> for NetworkMessageType {
    fn serialise(&self) -> Vec<u8> {
        match self {
            NetworkMessageType::GameStart => vec![0],
            NetworkMessageType::Input => vec![1],
        }
    }

    fn deserialize(bytes: Vec<u8>) -> NetworkMessageType {
        let byte = bytes.get(0).unwrap();
        match byte {
            0 => NetworkMessageType::GameStart,
            1 => NetworkMessageType::Input,
            _ => panic!("unknown message type"),
        }
    }
}
