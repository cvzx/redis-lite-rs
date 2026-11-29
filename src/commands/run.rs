use std::sync::Mutex;

use chrono::Utc;

use crate::commands::{Cmd, CmdError, CmdResult};
use crate::config::Config;
use crate::resp::Resp;
use crate::storage::{self, ExpiryStatus, Storage};
use crate::types::Key;
use crate::utils;

#[derive(Debug)]
pub struct CmdCtx<'a> {
    pub store: &'a Mutex<Storage>,
    pub config: &'a Config,
}

impl Cmd {
    pub fn run(self, ctx: &CmdCtx) -> CmdResult<Resp> {
        let resp = match self {
            Cmd::Ping(arg) => match arg {
                Some(arg) => Resp::BulkString(arg),
                None => Resp::SimpleString("PONG".into()),
            },
            Cmd::Echo(arg) => Resp::BulkString(arg),
            Cmd::Get(key) => match ctx.store.lock().unwrap().get(&key)? {
                Some(val) => Resp::BulkString(val),
                None => Resp::Null,
            },
            Cmd::Set(key, value, expiry_opt) => {
                let exp_at = expiry_opt.map(|exp| exp.to_datetime(Utc::now())).transpose()?;
                ctx.store.lock().unwrap().set(key, value, exp_at);

                Resp::SimpleString("OK".into())
            }
            Cmd::Lpush(key, values) => {
                let len = ctx.store.lock().unwrap().lpush(key, values)?;

                Resp::Integer(len as i64)
            }
            Cmd::Rpush(key, values) => {
                let len = ctx.store.lock().unwrap().rpush(key, values)?;

                Resp::Integer(len as i64)
            }
            Cmd::Lrange(key, start, end) => {
                let store = ctx.store.lock().unwrap();
                let bytes_vec = store.lrange(&key, start, end)?;
                let list = bytes_vec.into_iter().map(Resp::BulkString).collect();

                Resp::Array(list)
            }
            Cmd::Exists(keys) => {
                let store = ctx.store.lock().unwrap();
                let num_exist_keys = keys.iter().filter(|k| store.exist(k)).count();

                Resp::Integer(num_exist_keys as i64)
            }
            Cmd::Del(keys) => {
                let mut store = ctx.store.lock().unwrap();
                let mut num_del_keys = 0;

                for key in keys {
                    if store.delete(key) {
                        num_del_keys += 1
                    }
                }

                Resp::Integer(num_del_keys)
            }
            Cmd::Incr(key) => {
                let value = change_value(ctx.store, key, 1)?;

                Resp::Integer(value)
            }
            Cmd::Decr(key) => {
                let value = change_value(ctx.store, key, -1)?;

                Resp::Integer(value)
            }
            Cmd::Ttl(key) => {
                let expiry = ctx.store.lock().unwrap().expire_at(key);
                let ttl = match expiry {
                    ExpiryStatus::ExpiresAt(exp_at) => (exp_at - Utc::now()).num_seconds(),
                    ExpiryStatus::Persistent => -1,
                    ExpiryStatus::Missing => -2,
                };

                Resp::Integer(ttl)
            }
            Cmd::Pttl(key) => {
                let expiry = ctx.store.lock().unwrap().expire_at(key);
                let ttl = match expiry {
                    ExpiryStatus::ExpiresAt(exp_at) => (exp_at - Utc::now()).num_milliseconds(),
                    ExpiryStatus::Persistent => -1,
                    ExpiryStatus::Missing => -2,
                };

                Resp::Integer(ttl)
            }
            Cmd::Expire(key, ex) => {
                let exp_at = ex.to_datetime(Utc::now())?;
                let code = if ctx.store.lock().unwrap().expire(key, exp_at) { 1 } else { 0 };

                Resp::Integer(code)
            }
            Cmd::DbSize => {
                let size = ctx.store.lock().unwrap().size();

                Resp::Integer(size as i64)
            }
            Cmd::Save => {
                let db_path = ctx.config.db_path();
                let tmp_db_path = db_path.with_extension("tmp");
                let mut file = std::io::BufWriter::new(std::fs::File::create(&tmp_db_path)?);

                storage::dump(&mut file, &ctx.store.lock().unwrap())?;
                std::fs::rename(&tmp_db_path, db_path)?;

                Resp::SimpleString("OK".into())
            }
            Cmd::Reload => {
                let db_path = ctx.config.db_path();
                let tmp_db_path = db_path.with_extension("tmp");
                let mut file = std::io::BufWriter::new(std::fs::File::create(&tmp_db_path)?);

                {
                    let mut storage = ctx.store.lock().unwrap();

                    // dump storage to file
                    storage::dump(&mut file, &storage)?;
                    std::fs::rename(&tmp_db_path, &db_path)?;

                    // load storage from file
                    let mut file = std::io::BufReader::new(std::fs::File::open(&db_path)?);
                    storage::load(&mut file, &mut storage)?;
                }

                Resp::SimpleString("OK".into())
            }
            Cmd::Command => Resp::Null,
            Cmd::Client => Resp::SimpleString("OK".into()),
        };

        Ok(resp)
    }
}

fn change_value(store: &Mutex<Storage>, key: Key, delta: i64) -> CmdResult<i64> {
    let mut store = store.lock().unwrap();

    let mut val_int = match store.get(&key)? {
        Some(val) => utils::parse_ascii_int::<i64>(val).ok_or(CmdError::WrongInt)?,
        None => 0,
    };
    val_int = val_int.checked_add(delta).ok_or(CmdError::WrongInt)?;
    let value_bytes = val_int.to_string().into_bytes();

    let expiry = match store.expire_at(&key) {
        ExpiryStatus::ExpiresAt(t) => Some(t),
        _ => None,
    };

    store.set(key, value_bytes, expiry);

    Ok(val_int)
}
