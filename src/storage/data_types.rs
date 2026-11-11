use std::fmt;

use crate::utils::Bytes;

#[derive(Debug, Clone)]
pub enum DataType {
    String(Bytes),
    List(Vec<Bytes>),
}

impl fmt::Display for DataType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DataType::String(s) => {
                write!(f, "{}", String::from_utf8_lossy(s))
            }
            DataType::List(l) => {
                let list =
                    l.iter().map(|s| String::from_utf8_lossy(s)).collect::<Vec<_>>().join(", ");

                write!(f, "[{list}]")
            }
        }
    }
}
