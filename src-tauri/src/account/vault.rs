//! The account service serializes writes and runs blocking keychain calls off the UI thread.
//! The local file contains only a random handle and a recovery flag, never credentials.

use super::{Credentials, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};
use uuid::Uuid;
use zeroize::Zeroizing;

mod native;

const READ_ERROR: &str = "无法读取系统凭据，请解锁凭据库后重试，或断开并重新连接";
const SAVE_ERROR: &str = "无法保存到系统凭据库，仅本次有效";
const DELETE_ERROR: &str = "本机凭据尚未删除，请解锁凭据库后重试";
const MANUAL_DELETE: &str = "本机凭据记录异常，请在系统凭据管理器或钥匙串中检查并移除 com.cryptocointool.desktop.okx. 对应条目";

trait Keychain: Send + Sync {
    fn write(&self, target: &str, data: &mut [u8]) -> Result<()>;
    fn read(&self, target: &str) -> Result<Zeroizing<Vec<u8>>>;
    /// Deleting an already absent entry is a success.
    fn delete(&self, target: &str) -> Result<()>;
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    #[serde(deserialize_with = "canonical_id")]
    id: Uuid,
    enabled: bool,
}

// Accept only the same lowercase, hyphenated v4 IDs that we generate.
fn canonical_id<'de, D: serde::Deserializer<'de>>(input: D) -> std::result::Result<Uuid, D::Error> {
    let text = String::deserialize(input)?;
    Uuid::try_parse(&text)
        .ok()
        .filter(|id| {
            id.get_version_num() == 4
                && id.get_variant() == uuid::Variant::RFC4122
                && id.to_string() == text
        })
        .ok_or_else(|| serde::de::Error::custom("invalid account handle"))
}

impl Record {
    fn target(&self) -> String {
        format!("com.cryptocointool.desktop.okx.{}", self.id)
    }
}

pub(super) struct Vault {
    path: PathBuf,
    keychain: Box<dyn Keychain>,
    // Keep this run disconnected even if both disk and keychain become unwritable.
    blocked: AtomicBool,
}

#[derive(Default)]
pub(super) struct VaultStatus {
    pub remembered: bool,
    pub pending_delete: bool,
    pub warning: Option<&'static str>,
}

impl Vault {
    pub(super) fn new(dir: PathBuf) -> Self {
        Self {
            path: dir.join("okx-vault.json"),
            keychain: Box::new(native::System),
            blocked: AtomicBool::new(false),
        }
    }

    #[cfg(test)]
    pub(super) fn in_memory(dir: PathBuf) -> Self {
        Self {
            keychain: Box::new(tests::Memory::default()),
            ..Self::new(dir)
        }
    }

    fn record(&self) -> io::Result<Option<Record>> {
        let data = match fs::read(&self.path) {
            Ok(data) => data,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        serde_json::from_slice(&data)
            .map(Some)
            .map_err(|_| io::ErrorKind::InvalidData.into())
    }

    fn persist(&self, record: &Record) -> io::Result<()> {
        let dir = self.path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(dir)?;
        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(temp.as_file_mut(), record)?;
        temp.as_file().sync_all()?;
        temp.persist(&self.path).map_err(|e| e.error)?;
        Ok(())
    }

    pub(super) fn status(&self) -> VaultStatus {
        // A status check must never prompt for keychain access.
        match self.record() {
            Ok(None) => VaultStatus::default(),
            Ok(Some(record)) if !self.blocked.load(Ordering::Acquire) => VaultStatus {
                remembered: record.enabled,
                pending_delete: !record.enabled,
                warning: (!record.enabled).then_some(DELETE_ERROR),
            },
            Ok(Some(_)) | Err(_) => VaultStatus {
                pending_delete: true,
                warning: Some(MANUAL_DELETE),
                ..Default::default()
            },
        }
    }

    pub(super) fn save(&self, creds: &Credentials) -> Result<()> {
        if !matches!(self.record(), Ok(None)) {
            return Err("请先断开并忘记已保存的账户");
        }
        // Reserve enough room for JSON escaping so a reallocation cannot
        // leave an earlier copy of the secret in the allocator.
        let len = creds.site.len()
            + creds.api_key.len()
            + creds.secret_key.len()
            + creds.passphrase.len();
        let mut bytes = Zeroizing::new(Vec::with_capacity(128 + 6 * len));
        serde_json::to_writer(&mut *bytes, creds).map_err(|_| SAVE_ERROR)?;
        let mut record = Record {
            id: Uuid::new_v4(),
            enabled: false,
        };
        // Even a crash between keychain write and activation must leave a
        // retryable cleanup handle, never a partially enabled account.
        self.persist(&record).map_err(|_| SAVE_ERROR)?;
        if self.keychain.write(&record.target(), &mut bytes).is_err() {
            fs::remove_file(&self.path).map_err(|_| DELETE_ERROR)?;
            return Err(SAVE_ERROR);
        }
        record.enabled = true;
        if self.persist(&record).is_err() {
            self.forget()?;
            return Err(SAVE_ERROR);
        }
        self.blocked.store(false, Ordering::Release);
        Ok(())
    }

    pub(super) fn load(&self) -> Result<Credentials> {
        let record = self
            .record()
            .map_err(|_| MANUAL_DELETE)?
            .filter(|r| r.enabled && !self.blocked.load(Ordering::Acquire))
            .ok_or(READ_ERROR)?;
        let bytes = self.keychain.read(&record.target())?;
        serde_json::from_slice(&bytes).map_err(|_| READ_ERROR)
    }

    pub(super) fn forget(&self) -> Result<()> {
        let mut record = match self.record() {
            Ok(None) => return Ok(()),
            Ok(Some(record)) => record,
            Err(e) => {
                self.blocked.store(true, Ordering::Release);
                // A corrupt ID cannot be used to delete an arbitrary system entry.
                if e.kind() == io::ErrorKind::InvalidData {
                    let _ = fs::remove_file(&self.path);
                }
                return Err(MANUAL_DELETE);
            }
        };
        // Disable restore *before* the native delete. If that delete fails,
        // keep the ID so the user can retry even after a restart.
        let disabled = !record.enabled || {
            record.enabled = false;
            self.persist(&record).is_ok()
        };
        self.blocked.store(!disabled, Ordering::Release);
        if self.keychain.delete(&record.target()).is_err() {
            return Err(if disabled {
                DELETE_ERROR
            } else {
                MANUAL_DELETE
            });
        }
        fs::remove_file(&self.path).map_err(|_| MANUAL_DELETE)
    }
}

#[cfg(test)]
mod tests;
