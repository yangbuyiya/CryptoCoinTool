use super::*;
use std::{collections::HashMap, sync::Mutex};

#[derive(Default)]
pub(super) struct Memory(Mutex<HashMap<String, Zeroizing<Vec<u8>>>>);

impl Keychain for Memory {
    fn write(&self, target: &str, data: &mut [u8]) -> Result<()> {
        self.0
            .lock()
            .unwrap()
            .insert(target.to_string(), Zeroizing::new(data.to_vec()));
        Ok(())
    }

    fn read(&self, target: &str) -> Result<Zeroizing<Vec<u8>>> {
        self.0
            .lock()
            .unwrap()
            .get(target)
            .cloned()
            .ok_or(READ_ERROR)
    }

    fn delete(&self, target: &str) -> Result<()> {
        self.0.lock().unwrap().remove(target);
        Ok(())
    }
}

struct Locked;

impl Keychain for Locked {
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

fn sample() -> Credentials {
    Credentials {
        site: "global".into(),
        api_key: "test-key-ONLY".into(),
        secret_key: "test-secret-ONLY".into(),
        passphrase: "虚构-测试-ONLY".into(),
    }
}

fn assert_round_trip(vault: &Vault) {
    let original = sample();
    vault.save(&original).unwrap();
    let record = fs::read_to_string(&vault.path).unwrap();
    for value in [
        &original.site,
        &original.api_key,
        &original.secret_key,
        &original.passphrase,
    ] {
        assert!(!record.contains(value));
    }
    assert!(vault.status().remembered);
    let recovered = vault.load().unwrap();
    assert!(recovered.site == original.site);
    assert!(recovered.api_key == original.api_key);
    assert!(recovered.secret_key == original.secret_key);
    assert!(recovered.passphrase == original.passphrase);
    assert!(vault.save(&original).is_err());
}

#[test]
fn isolated_record_never_contains_secrets_or_other_accounts() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault::in_memory(dir.path().into());
    assert!(!vault.status().remembered);
    assert!(vault.load().is_err());
    assert!(!vault.path.exists());
    vault.keychain.write("another-app", &mut [7]).unwrap();
    assert_round_trip(&vault);
    vault.forget().unwrap();
    assert!(vault.load().is_err());
    assert!(!vault.path.exists());
    assert_eq!(&**vault.keychain.read("another-app").unwrap(), &[7]);
}

#[test]
fn failed_save_never_falls_back_to_plaintext() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault {
        keychain: Box::new(Locked),
        ..Vault::in_memory(dir.path().into())
    };
    assert_eq!(vault.save(&sample()), Err(SAVE_ERROR));
    assert!(!vault.status().remembered);
    assert!(!vault.status().pending_delete);
    assert!(fs::read_dir(dir.path()).unwrap().next().is_none());
}

#[test]
fn failed_deletion_disables_restore_across_restart_and_supports_retry() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault::in_memory(dir.path().into());
    vault.save(&sample()).unwrap();
    let target = vault.record().unwrap().unwrap().target();
    let locked = Vault {
        keychain: Box::new(Locked),
        ..Vault::in_memory(dir.path().into())
    };
    assert_eq!(locked.load().err(), Some(READ_ERROR));
    assert!(locked.status().remembered);
    assert_eq!(locked.forget(), Err(DELETE_ERROR));
    let reopened = Vault {
        keychain: vault.keychain,
        ..Vault::new(dir.path().into())
    };
    assert!(reopened.status().pending_delete);
    assert!(!reopened.status().remembered);
    assert!(reopened.keychain.read(&target).is_ok());
    assert!(reopened.load().is_err());
    assert!(reopened.save(&sample()).is_err());
    reopened.forget().unwrap();
    assert!(reopened.keychain.read(&target).is_err());
    assert!(!reopened.status().pending_delete);
    reopened.forget().unwrap();
}

#[test]
fn damaged_handle_never_selects_an_arbitrary_target() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault::in_memory(dir.path().into());
    for id in [
        "another-app",
        "00000000-0000-0000-0000-000000000000",
        "A2A101A3-2020-4444-A145-B6487D1FB224",
        "a2a101a320204444a145b6487d1fb224",
        "a2a101a3-2020-1444-a145-b6487d1fb224",
        "a2a101a3-2020-4444-0145-b6487d1fb224",
    ] {
        let data = serde_json::json!({"id":id, "enabled":true});
        fs::write(&vault.path, data.to_string()).unwrap();
        assert!(!vault.status().remembered);
        assert_eq!(vault.load().err(), Some(MANUAL_DELETE));
        assert_eq!(vault.forget(), Err(MANUAL_DELETE));
    }
    fs::write(&vault.path, b"{").unwrap();
    assert_eq!(vault.load().err(), Some(MANUAL_DELETE));
}

#[test]
fn restore_stays_blocked_when_a_pending_marker_could_not_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault::in_memory(dir.path().into());
    vault.save(&sample()).unwrap();
    let old_marker = fs::read(&vault.path).unwrap();
    fs::write(&vault.path, b"{").unwrap();
    assert_eq!(vault.forget(), Err(MANUAL_DELETE));
    // Recovering the old marker after the failure cannot re-enable this session.
    fs::write(&vault.path, old_marker).unwrap();
    assert!(vault.record().unwrap().unwrap().enabled);
    assert!(vault.status().pending_delete);
    assert_eq!(vault.status().warning, Some(MANUAL_DELETE));
    assert!(!vault.status().remembered);
    assert!(vault.load().is_err());
    vault.forget().unwrap();
    assert!(!vault.status().pending_delete);
    assert_round_trip(&vault);
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
#[ignore = "requires an interactive system keychain; only touches a fresh random test entry"]
fn native_round_trip_and_remove() {
    struct Cleanup<'a>(&'a Vault);
    impl Drop for Cleanup<'_> {
        fn drop(&mut self) {
            let _ = self.0.forget();
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let vault = Vault::new(dir.path().into());
    let _cleanup = Cleanup(&vault);
    assert_round_trip(&vault);
    let target = vault.record().unwrap().unwrap().target();
    let reopened = Vault::new(dir.path().into());
    assert!(reopened.load().is_ok());
    reopened.forget().unwrap();
    assert!(vault.keychain.read(&target).is_err());
    assert!(!vault.path.exists());
}
