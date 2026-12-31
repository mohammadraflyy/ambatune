//! The Linux side of google.rs's credential store: the desktop's keyring, over the Secret Service
//! D-Bus API.

use std::collections::HashMap;
use std::time::Duration;

use secret_service::blocking::SecretService;
use secret_service::{EncryptionType, Error};

fn attributes(target: &str) -> HashMap<&str, &str> {
    HashMap::from([("application", "ambatune"), ("target", target)])
}

/// Secrets cross the bus encrypted.
pub fn connect() -> Result<SecretService<'static>, Error> {
    SecretService::connect(EncryptionType::Dh)
}

/// May show the keyring's unlock prompt, so never call it on the UI thread.
pub fn write(target: &str, user: &str, secret: &str) -> Result<(), String> {
    store(target, user, secret).map_err(|e| format!("No system keyring (GNOME Keyring or KWallet) answered: {e}"))
}

fn store(target: &str, user: &str, secret: &str) -> Result<(), Error> {
    let keyring = connect()?;
    let collection = match keyring.get_default_collection() {
        Err(Error::NoResult) => keyring.create_collection("Default", "default")?,
        found => found?,
    };
    if collection.is_locked()? {
        collection.unlock()?;
    }
    let mut attrs = attributes(target);
    attrs.insert("user", user);
    collection.create_item(target, attrs, secret.as_bytes(), true, "text/plain")?;
    // Replacing goes by all attributes, so an entry under the account's former email is still there.
    for item in keyring.search_items(attributes(target))?.unlocked {
        if item.get_attributes()?.get("user").map(String::as_str) != Some(user) {
            item.delete()?;
        }
    }
    Ok(())
}

/// (user name, secret). Runs on the UI thread: never prompts, and gives up on a silent keyring.
pub fn read(target: &str) -> Option<(String, String)> {
    let target = target.to_string();
    match crate::win::answer_within(Duration::from_secs(2), move || find(&target)) {
        Some(Ok(found)) => found,
        Some(Err(e)) => {
            eprintln!("keyring: {e}");
            None
        }
        None => {
            eprintln!("keyring: no answer");
            None
        }
    }
}

fn find(target: &str) -> Result<Option<(String, String)>, Error> {
    let keyring = connect()?;
    let items = keyring.search_items(attributes(target))?;
    let Some(item) = items.unlocked.first() else {
        if !items.locked.is_empty() {
            eprintln!("keyring: locked, so sync stays signed out");
        }
        return Ok(None);
    };
    let user = item.get_attributes()?.remove("user").unwrap_or_default();
    Ok(Some((user, String::from_utf8_lossy(&item.get_secret()?).into_owned())))
}

pub fn delete(target: &str) {
    let remove = || -> Result<(), Error> {
        let keyring = connect()?;
        let items = keyring.search_items(attributes(target))?;
        for item in items.unlocked.iter().chain(&items.locked) {
            item.delete()?;
        }
        Ok(())
    };
    if let Err(e) = remove() {
        eprintln!("keyring: {e}");
    }
}
