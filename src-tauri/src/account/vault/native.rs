use super::{Keychain, Result, Zeroizing, DELETE_ERROR, READ_ERROR, SAVE_ERROR};

pub(super) struct System;

#[cfg(windows)]
mod windows {
    use super::*;
    use windows_sys::Win32::{
        Foundation::{GetLastError, ERROR_NOT_FOUND},
        Security::Credentials::{
            CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW,
            CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
        },
    };
    use zeroize::Zeroize;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    impl Keychain for System {
        fn write(&self, target: &str, data: &mut [u8]) -> Result<()> {
            if data.is_empty() || data.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
                return Err(SAVE_ERROR);
            }
            let mut name = wide(target);
            let mut user = wide("TICK");
            let credential = CREDENTIALW {
                Type: CRED_TYPE_GENERIC,
                Persist: CRED_PERSIST_LOCAL_MACHINE,
                TargetName: name.as_mut_ptr(),
                UserName: user.as_mut_ptr(),
                CredentialBlob: data.as_mut_ptr(),
                CredentialBlobSize: data.len() as u32,
                ..Default::default()
            };
            // SAFETY: the terminated strings and bounded input slice live through the call.
            if unsafe { CredWriteW(&credential, 0) } == 0 {
                return Err(SAVE_ERROR);
            }
            Ok(())
        }

        fn read(&self, target: &str) -> Result<Zeroizing<Vec<u8>>> {
            let name = wide(target);
            let mut entry = std::ptr::null_mut();
            // SAFETY: the API returns a single allocation on success. Copy and
            // scrub its binary blob while the allocation is live, then free it once.
            unsafe {
                if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut entry) == 0
                    || entry.is_null()
                {
                    return Err(READ_ERROR);
                }
                let ptr = (*entry).CredentialBlob;
                let size = (*entry).CredentialBlobSize;
                let result = if ptr.is_null() || size == 0 || size > CRED_MAX_CREDENTIAL_BLOB_SIZE {
                    Err(READ_ERROR)
                } else {
                    let blob = std::slice::from_raw_parts_mut(ptr, size as usize);
                    let copy = Zeroizing::new(blob.to_vec());
                    blob.zeroize();
                    Ok(copy)
                };
                CredFree(entry.cast());
                result
            }
        }

        fn delete(&self, target: &str) -> Result<()> {
            let name = wide(target);
            // SAFETY: the terminated target lives until CredDeleteW returns.
            unsafe {
                if CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) == 0
                    && GetLastError() != ERROR_NOT_FOUND
                {
                    return Err(DELETE_ERROR);
                }
            }
            Ok(())
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use security_framework::passwords::{
        delete_generic_password_options, generic_password, set_generic_password_options,
        PasswordOptions,
    };

    fn local_entry(target: &str) -> PasswordOptions {
        let mut options = PasswordOptions::new_generic_password(target, "TICK");
        options.set_access_synchronized(Some(false));
        options
    }

    impl Keychain for System {
        fn write(&self, target: &str, data: &mut [u8]) -> Result<()> {
            set_generic_password_options(data, local_entry(target)).map_err(|_| SAVE_ERROR)
        }

        fn read(&self, target: &str) -> Result<Zeroizing<Vec<u8>>> {
            generic_password(local_entry(target))
                .map(Zeroizing::new)
                .map_err(|_| READ_ERROR)
        }

        fn delete(&self, target: &str) -> Result<()> {
            const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;
            match delete_generic_password_options(local_entry(target)) {
                Ok(()) => Ok(()),
                Err(e) if e.code() == ERR_SEC_ITEM_NOT_FOUND => Ok(()),
                Err(_) => Err(DELETE_ERROR),
            }
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
impl Keychain for System {
    fn write(&self, _: &str, _: &mut [u8]) -> Result<()> {
        Err(SAVE_ERROR)
    }

    fn read(&self, _: &str) -> Result<Zeroizing<Vec<u8>>> {
        Err(READ_ERROR)
    }

    fn delete(&self, _: &str) -> Result<()> {
        Err(DELETE_ERROR)
    }
}
