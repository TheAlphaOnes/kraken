//! What <https://skills.sh> knows: which skills there are, how many use them, and
//! who looked at them. It gets the words of a search and nothing else.

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use super::repository::Address;
use crate::web::{self, Failure, curl};

const HOME: &str = "https://skills.sh/api";
const LONGEST: usize = 2 * 1024 * 1024;
/// More is no help, because a search is faster than a long list.
const MOST: usize = 30;

/// A skill that can be added.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    /// The repository on GitHub, such as `owner/name`.
    pub source: String,
    pub skill_id: String,
    pub name: String,
    #[serde(default)]
    pub installs: u64,
}

/// What one of those who check skills says. They do not always agree.
#[derive(Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Audit {
    pub provider: String,
    pub status: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub audited_at: String,
}

pub fn popular() -> Result<Vec<Listed>, String> {
    ask(&mut curl(LONGEST).arg(format!("{HOME}/skills/all-time/0"))).map(|answer| listed(&answer)).map_err(explain)
}

pub fn search(query: &str) -> Result<Vec<Listed>, String> {
    let query = query.trim();
    // The site refuses less.
    if query.chars().count() < 2 {
        return Ok(Vec::new());
    }
    let query: String = query.chars().take(100).collect();
    let mut command = curl(LONGEST);
    command.args(["--get", "--data-urlencode", &format!("q={query}"), "--data", "limit=50"]);
    ask(command.arg(format!("{HOME}/search"))).map(|answer| listed(&answer)).map_err(explain)
}

/// Empty when nobody checked it yet.
pub fn audits(address: &Address) -> Result<Vec<Audit>, String> {
    let place = format!("{HOME}/v1/skills/audit/{}/{}", address.repository, web::escape(&address.skill));
    match ask(curl(LONGEST).arg(place)) {
        Ok(answer) => Ok(sound(&answer["audits"])),
        Err(Failure::Status(404)) => Ok(Vec::new()),
        Err(failure) => Err(explain(failure)),
    }
}

fn ask(command: &mut std::process::Command) -> Result<Value, Failure> {
    let bytes = web::load(command)?;
    serde_json::from_slice(&bytes).map_err(|error| Failure::Unreachable(format!("the answer is damaged: {error}")))
}

fn explain(failure: Failure) -> String {
    match failure {
        Failure::Status(429) => "skills.sh gets too many questions right now. Try again in a minute.".to_owned(),
        Failure::Status(status) => format!("skills.sh does not work right now (error {status}). Try again later."),
        Failure::TooLarge => "The answer of skills.sh is too large.".to_owned(),
        Failure::Unreachable(reason) => format!("Could not reach skills.sh. Check your connection. {reason}"),
    }
}

/// Some are not on GitHub, but on a site of their own. Those are left out.
fn listed(answer: &Value) -> Vec<Listed> {
    let all: Vec<Listed> = sound(&answer["skills"]);
    all.into_iter().filter(|skill| Address::new(&skill.source, &skill.skill_id).is_ok()).take(MOST).collect()
}

/// One that is damaged does not hide the others.
fn sound<T: DeserializeOwned>(list: &Value) -> Vec<T> {
    list.as_array().into_iter().flatten().filter_map(|one| T::deserialize(one).ok()).collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn lists_only_what_is_on_github() {
        let answer = json!({ "skills": [
            { "source": "a/b", "skillId": "one", "name": "One", "installs": 3, "isOfficial": true },
            { "source": "open.example.cn", "skillId": "two", "name": "two", "installs": 9 },
            { "source": "a/b", "skillId": "../x", "name": "x", "installs": 9 },
            { "source": "a/b" },
            { "source": "a/b", "skillId": "ckm:design", "name": "ckm:design" },
        ] });
        let names: Vec<String> = listed(&answer).into_iter().map(|skill| skill.skill_id).collect();
        assert_eq!(names, ["one", "ckm:design"]);
        assert!(listed(&json!({ "error": "x" })).is_empty());
    }

    #[test]
    fn keeps_each_audit_apart() {
        let answer = json!([
            { "provider": "Socket", "status": "pass", "summary": "No alerts", "auditedAt": "2026-12-21T10:00:48.713Z" },
            { "provider": "Snyk", "status": "fail" },
        ]);
        let audits: Vec<Audit> = sound(&answer);
        assert_eq!(audits.len(), 2);
        assert_eq!((audits[1].status.as_str(), audits[1].audited_at.as_str()), ("fail", ""));
    }

    #[test]
    #[ignore = "needs the network"]
    fn asks_the_real_site() {
        assert!(popular().unwrap().len() > 20);
        assert!(!search("code review & more").unwrap().is_empty());
        assert!(!audits(&Address::new("anthropics/skills", "pdf").unwrap()).unwrap().is_empty());
        assert!(audits(&Address::new("nobody/none", "none").unwrap()).unwrap().is_empty());
    }
}
