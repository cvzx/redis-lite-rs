use crate::Bytes;

#[derive(Debug, Clone)]
pub enum DataType {
    String(Bytes),
    List(Vec<Bytes>),
}
