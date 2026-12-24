//! The values of the servers, such as keys. Only the keychain of the system has them.

use std::collections::BTreeMap;

/// By the name of the variable or the header.
pub type Values = BTreeMap<String, String>;

pub fn read(id: &str) -> Result<Values, String> {
    let Some(text) = place::get(id)? else { return Ok(Values::new()) };
    // Without the reason, which could quote the text.
    serde_json::from_str(&text).map_err(|_| "The values in the keychain are damaged. Set them again.".to_owned())
}

pub fn write(id: &str, values: &Values) -> Result<(), String> {
    if values.is_empty() {
        return remove(id);
    }
    let text = serde_json::to_string(values).map_err(|_| "Could not save the values.".to_owned())?;
    place::set(id, &text)
}

pub fn remove(id: &str) -> Result<(), String> {
    place::delete(id)
}

#[cfg(not(test))]
mod place {
    use keyring::{Entry, Error};

    const SERVICE: &str = "KrakenCode tool servers";

    fn entry(id: &str) -> Result<Entry, String> {
        Entry::new(SERVICE, id).map_err(told)
    }

    fn told(error: Error) -> String {
        format!("The keychain of this computer does not answer. Unlock it and allow KrakenCode. {error}")
    }

    pub fn get(id: &str) -> Result<Option<String>, String> {
        match entry(id)?.get_password() {
            Ok(text) => Ok(Some(text)),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(told(error)),
        }
    }

    pub fn set(id: &str, text: &str) -> Result<(), String> {
        entry(id)?.set_password(text).map_err(told)
    }

    pub fn delete(id: &str) -> Result<(), String> {
        match entry(id)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(told(error)),
        }
    }
}

/// So that no test can reach the keychain of the user.
#[cfg(test)]
mod place {
    use std::{collections::HashMap, sync::Mutex};

    static KEPT: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

    fn with<T>(work: impl FnOnce(&mut HashMap<String, String>) -> T) -> Result<T, String> {
        Ok(work(KEPT.lock().map_err(|error| error.to_string())?.get_or_insert_default()))
    }

    pub fn get(id: &str) -> Result<Option<String>, String> {
        with(|kept| kept.get(id).cloned())
    }

    pub fn set(id: &str, text: &str) -> Result<(), String> {
        with(|kept| drop(kept.insert(id.to_owned(), text.to_owned())))
    }

    pub fn delete(id: &str) -> Result<(), String> {
        with(|kept| drop(kept.remove(id)))
    }
}
