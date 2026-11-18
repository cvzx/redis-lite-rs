//use std::str::FromStr;
//
//use bytes::{Buf, Bytes};
//
//use crate::resp::{Resp, RespError, RespResult};
//
//impl Resp {
//    pub fn encode(&self) -> Bytes {
//        todo!();
//    }
//}

//async fn write_to<S>(resp: Resp, writer: &mut S) -> Result<(), RespError>
//where
//    S: AsyncWrite + Unpin,
//{
//    match resp {
//        Resp::SimpleString(str) => {
//            writer.write_u8(b'+').await?;
//            writer.write_all(str.as_bytes()).await?;
//            writer.write_all(b"\r\n").await?;
//        }
//        Resp::Error(str) => {
//            writer.write_u8(b'-').await?;
//            writer.write_all(str.as_bytes()).await?;
//            writer.write_all(b"\r\n").await?;
//        }
//        Resp::Integer(int) => {
//            writer.write_u8(b':').await?;
//            writer.write_all(int.to_string().as_bytes()).await?;
//            writer.write_all(b"\r\n").await?;
//        }
//        Resp::BulkString(bin_string) => {
//            writer.write_u8(b'$').await?;
//            writer.write_all(bin_string.len().to_string().as_bytes()).await?;
//            writer.write_all(b"\r\n").await?;
//            writer.write_all(&bin_string).await?;
//            writer.write_all(b"\r\n").await?;
//        }
//        Resp::Array(commands) => {
//            writer.write_u8(b'*').await?;
//            writer.write_all(commands.len().to_string().as_bytes()).await?;
//            writer.write_all(b"\r\n").await?;
//
//            for cmd in commands {
//                Box::pin(write_to(cmd, writer)).await?;
//            }
//        }
//        Resp::Null => {
//            writer.write_u8(b'_').await?;
//            writer.write_all(b"\r\n").await?;
//        }
//    }
//
//    Ok(())
//}
