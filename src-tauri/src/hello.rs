//! The user can say who they are, with Google. The team then gets a name and an email address,
//! and nothing else. No key of Google is kept, and nothing of the app depends on it.

use std::{
    fs,
    io::ErrorKind,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, State, async_runtime::spawn_blocking};
use tauri_plugin_opener::OpenerExt;

use crate::{
    agents::protocol::text,
    saving,
    servers::sign_in::{self, App},
};

/// Set while the app is built. Without all three, nobody is asked.
/// The secret is none: Google gives one to each desktop app, and everybody can read it there.
const CLIENT: Option<&str> = option_env!("KRAKEN_GOOGLE_CLIENT");
const SECRET: Option<&str> = option_env!("KRAKEN_GOOGLE_SECRET");
/// Gets `{"idToken": "…"}` and has to check it with Google.
const TEAM: Option<&str> = option_env!("KRAKEN_HELLO_URL");

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Person {
    name: String,
    email: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hello {
    can_sign_in: bool,
    person: Option<Person>,
}

/// Counts the sign-ins, so that a new one or a cancel ends the one before.
#[derive(Default)]
pub struct SignIns(Arc<AtomicU32>);

fn file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_config_dir().map_err(|error| error.to_string())?.join("person.json"))
}

/// What Google says about the user. It came from Google itself, so its signature says nothing more.
fn person_in(id_token: &str) -> Option<Person> {
    let claims = URL_SAFE_NO_PAD.decode(id_token.split('.').nth(1)?).ok()?;
    let claims: Value = serde_json::from_slice(&claims).ok()?;
    let email = text(&claims, "/email").to_owned();
    let name = text(&claims, "/name");
    let name = if name.is_empty() { &email } else { name }.to_owned();
    (!email.is_empty()).then_some(Person { name, email })
}

#[tauri::command]
pub fn hello_read(app: AppHandle) -> Result<Hello, String> {
    let person = match fs::read_to_string(file(&app)?) {
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(error) => return Err(format!("Could not read who you are: {error}")),
        // A damaged one only means that the user can sign in again.
        Ok(text) => serde_json::from_str(&text).ok(),
    };
    Ok(Hello { can_sign_in: CLIENT.is_some() && SECRET.is_some() && TEAM.is_some(), person })
}

#[tauri::command]
pub async fn hello_sign_in(app: AppHandle, turns: State<'_, SignIns>) -> Result<Person, String> {
    let (Some(client), Some(secret), Some(team)) = (CLIENT, SECRET, TEAM) else {
        return Err("This build of KrakenCode has no sign-in.".to_owned());
    };
    let turns = turns.0.clone();
    let turn = turns.fetch_add(1, Ordering::Relaxed) + 1;
    let work = move || {
        let google = App {
            authorize_url: "https://accounts.google.com/o/oauth2/v2/auth",
            token_url: "https://oauth2.googleapis.com/token",
            client,
            secret,
            scopes: "openid email profile",
        };
        let show = |page: &str| app.opener().open_url(page, None::<&str>).map_err(|error| format!("Could not open the browser: {error}"));
        let is_wanted = || turns.load(Ordering::Relaxed) == turn;
        sign_in::with_app(&google, show, is_wanted, |answer| {
            let id_token = text(answer, "/id_token");
            let person = person_in(id_token).ok_or("Google did not say who you are. Try again.")?;
            sign_in::tell(team, &json!({ "idToken": id_token }))?;
            let text = serde_json::to_string(&person).map_err(|error| error.to_string())?;
            let path = file(&app)?;
            fs::create_dir_all(path.parent().unwrap_or(&path)).and_then(|()| saving::write(&path, &text)).map_err(|error| format!("Could not keep who you are: {error}"))?;
            Ok(person)
        })
    };
    spawn_blocking(work).await.map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn hello_cancel(turns: State<'_, SignIns>) {
    turns.0.fetch_add(1, Ordering::Relaxed);
}

/// Forgets it on this computer.
#[tauri::command]
pub fn hello_sign_out(app: AppHandle) -> Result<(), String> {
    match fs::remove_file(file(&app)?) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(format!("Could not sign out: {error}")),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_who_it_is() {
        let token = |claims: Value| format!("head.{}.signature", URL_SAFE_NO_PAD.encode(claims.to_string()));
        let person = |name: &str| Some(Person { name: name.to_owned(), email: "a@b.c".to_owned() });
        assert_eq!(person_in(&token(json!({ "name": "Ana", "email": "a@b.c" }))), person("Ana"));
        assert_eq!(person_in(&token(json!({ "email": "a@b.c" }))), person("a@b.c"));
        assert_eq!(person_in(&token(json!({ "name": "Ana" }))), None);
        assert_eq!(person_in("nonsense"), None);
    }
}
