//! GitHub, through its own program `gh` with the user's own login. KrakenCode never
//! sees a token. What others wrote there is only passed on as text.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, State};

use super::{
    Projects,
    config_folder,
    git::{self, first_line},
    program,
    publish::{expect_branch, plain_command},
    remote, with_root,
    worktrees::{self, Worktree},
};
use crate::agents::environment;

const PATIENCE: Duration = Duration::from_secs(30);
/// The end of a log says what went wrong.
const LONGEST_LOG: usize = 6_000;
const MOST_LOGS: usize = 3;
/// What the page of a run shows of one.
const LONGEST_SHOWN_LOG: usize = 200_000;
const LARGEST_TEMPLATE: u64 = 20_000;

/// Whether the user can work with GitHub here.
#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Hub {
    /// The repository is somewhere else, or nowhere.
    Elsewhere,
    /// The program is not there. The command is for a terminal.
    Missing { command: Option<&'static str>, url: &'static str },
    SignedOut { command: String },
    Ready { pull_request: Option<PullRequest> },
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    number: u64,
    title: String,
    url: String,
    /// `open`, `merged` or `closed`.
    state: String,
    is_draft: bool,
    base: String,
    /// `approved`, `changesRequested` or `needed`. `None` when nobody has to look.
    review: Option<&'static str>,
    has_conflicts: bool,
    /// The rules of the repository do not allow a merge yet.
    is_blocked: bool,
    /// GitHub merges it when its rules allow that.
    merges_itself: bool,
    /// The last commit that is in it.
    commit: String,
    /// As GitHub writes it. `None` until it is merged.
    merged_at: Option<String>,
    checks: Vec<Check>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Check {
    name: String,
    /// `passed`, `failed`, `running` or `skipped`.
    state: &'static str,
    url: String,
}

/// One of the list.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    number: u64,
    title: String,
    author: String,
    url: String,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    PullRequest,
    Issue,
}

impl Kind {
    /// The command of `gh`.
    fn word(self) -> &'static str {
        match self {
            Self::PullRequest => "pr",
            Self::Issue => "issue",
        }
    }
}

/// Which ones a list has. `Mine` are open ones that have to do with the user.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Which {
    Mine,
    Open,
    Closed,
}

/// A pull request or an issue, as a list shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    #[serde(flatten)]
    listed: Listed,
    kind: &'static str,
    /// `open`, `draft`, `merged` or `closed`.
    state: String,
    labels: Vec<String>,
    /// Why it waits for the user: `review`, `failed`, `changes` or `conflicts`.
    why: Option<&'static str>,
    /// As GitHub writes it, such as `2026-01-02T03:04:05Z`.
    updated_at: String,
}

/// One with everything that its page shows.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    #[serde(flatten)]
    item: Item,
    body: String,
    /// What people wrote under it, the oldest first.
    remarks: Vec<Remark>,
    /// Only for a pull request.
    pull_request: Option<PullRequest>,
    branch: String,
    additions: u64,
    deletions: u64,
    files: u64,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Remark {
    author: String,
    body: String,
    /// `approved` or `changesRequested`, for a review that says so.
    verdict: Option<&'static str>,
    written_at: String,
}

/// One run of a workflow on GitHub Actions.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    id: u64,
    number: u64,
    /// The commit or the pull request that it is about.
    title: String,
    workflow: String,
    branch: String,
    commit: String,
    /// What started it, such as `push`.
    event: String,
    /// See `run_state`.
    state: &'static str,
    /// Counts up each time that it runs again.
    attempt: u64,
    started_at: String,
    updated_at: String,
    url: String,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunDetails {
    #[serde(flatten)]
    run: Run,
    jobs: Vec<Job>,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    id: u64,
    #[serde(flatten)]
    part: Part,
    steps: Vec<Part>,
}

/// A job, or a step in it.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    name: String,
    state: &'static str,
    /// Empty before it starts and before it ends.
    started_at: String,
    ended_at: String,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RunStep {
    Again,
    /// Only the jobs that failed, and those that need them.
    FailedAgain,
    Cancel,
}

/// What a new pull request can begin with.
#[derive(Debug, PartialEq, Serialize)]
pub struct Draft {
    title: String,
    body: String,
    base: String,
}

/// What an agent has to know to write the text of a pull request.
pub struct Work {
    pub commits: String,
    pub summary: String,
    pub patch: String,
    pub template: Option<String>,
}

#[derive(Clone, Copy, Deserialize, Serialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Method {
    Squash,
    Merge,
    Rebase,
}

/// The program, for one repository.
struct Gh {
    program: PathBuf,
    root: PathBuf,
}

impl Gh {
    fn find(root: &Path) -> Result<Self, String> {
        let program = environment::find("gh").ok_or("The GitHub program “gh” is not installed.")?;
        Ok(Self { program, root: root.to_owned() })
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = plain_command(&self.program, &self.root);
        command.env("GH_PROMPT_DISABLED", "1").env("GH_NO_UPDATE_NOTIFIER", "1").args(args);
        command
    }

    fn run(&self, args: &[&str], input: &[u8]) -> Result<String, String> {
        let output = program::run("GitHub", &mut self.command(args), Some(PATIENCE), input)?;
        Ok(String::from_utf8_lossy(&output).into_owned())
    }

    /// A transfer, which takes as long as it takes.
    fn run_stoppable(&self, args: &[&str]) -> Result<(), String> {
        program::run_stoppable("GitHub", &mut self.command(args), None, b"").map(drop)
    }

    fn json(&self, args: &[&str]) -> Result<Value, String> {
        serde_json::from_str(&self.run(args, b"")?).map_err(|error| format!("GitHub gave an answer that cannot be read: {error}"))
    }

    fn pull_request(&self) -> Result<Option<PullRequest>, String> {
        match self.json(&["pr", "view", "--json", PULL_REQUEST]) {
            Ok(found) => Ok(Some(read_pull_request(&found))),
            Err(error) if error.contains("no pull requests found") => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn look(&self, host: &str) -> Result<Hub, String> {
        match self.pull_request() {
            Ok(pull_request) => Ok(Hub::Ready { pull_request }),
            Err(error) if error.contains("gh auth login") || error.contains("authentication token") => {
                Ok(Hub::SignedOut { command: format!("gh auth login --hostname {host}") })
            }
            Err(error) => Err(error),
        }
    }

    fn create(&self, branch: &str, new: &NewPullRequest) -> Result<PullRequest, String> {
        if let Some(open) = self.pull_request()?.filter(|found| found.state == "open") {
            return Ok(open);
        }
        let head = head_of(&self.root, branch)?;
        let mut args = vec!["pr", "create", "--title", &new.title, "--base", &new.base, "--head", &head, "--body-file", "-"];
        if new.is_draft {
            args.push("--draft");
        }
        self.run(&args, new.body.as_bytes())?;
        self.pull_request()?.ok_or_else(|| "The pull request is made, but GitHub does not show it yet.".to_owned())
    }

    fn change(&self, number: u64, step: Step) -> Result<(), String> {
        let number = &number.to_string();
        let args: &[&str] = match step {
            Step::Ready => &["pr", "ready", number],
            Step::Draft => &["pr", "ready", number, "--undo"],
            Step::Close => &["pr", "close", number],
            Step::Reopen => &["pr", "reopen", number],
            Step::Wait => &["pr", "merge", number, "--disable-auto"],
        };
        self.run(args, b"").map(drop)
    }

    /// `later` leaves it to GitHub, as soon as the rules of the repository allow it.
    fn merge(&self, number: u64, method: Method, commit: &str, later: bool) -> Result<(), String> {
        git::check_tree(commit)?;
        let method = match method {
            Method::Squash => "--squash",
            Method::Merge => "--merge",
            Method::Rebase => "--rebase",
        };
        // Only what the user saw. Somebody can have pushed since.
        let number = number.to_string();
        let mut args = vec!["pr", "merge", &number, method, "--match-head-commit", commit];
        if later {
            args.push("--auto");
        }
        self.run(&args, b"").map(drop)
    }

    /// The first one is what the user or the repository prefers.
    fn methods(&self) -> Result<Vec<Method>, String> {
        let fields = "mergeCommitAllowed,squashMergeAllowed,rebaseMergeAllowed,viewerDefaultMergeMethod";
        let rules = self.json(&["repo", "view", "--json", fields])?;
        let all = [
            (Method::Squash, "squashMergeAllowed", "SQUASH"),
            (Method::Merge, "mergeCommitAllowed", "MERGE"),
            (Method::Rebase, "rebaseMergeAllowed", "REBASE"),
        ];
        let mut allowed: Vec<_> = all.iter().filter(|(_, rule, _)| rules[*rule] == true).collect();
        allowed.sort_by_key(|(_, _, name)| rules["viewerDefaultMergeMethod"] != *name);
        Ok(allowed.into_iter().map(|(method, _, _)| *method).collect())
    }

    /// The checks that failed, each with the end of its log.
    fn failures(&self) -> Result<String, String> {
        let found = self.pull_request()?.ok_or(NO_PULL_REQUEST)?;
        let failed: Vec<_> = found.checks.iter().filter(|check| check.state == "failed").collect();
        if failed.is_empty() {
            return Err("No check has failed.".to_owned());
        }
        let mut text = format!("These checks of pull request #{} failed. Find the reason and fix it.", found.number);
        for (i, check) in failed.iter().enumerate() {
            text.push_str(&format!("\n\n{} ({})", check.name, check.url));
            // Only GitHub's own checks have a log here.
            let Some(job) = job_of(&check.url).filter(|_| i < MOST_LOGS) else { continue };
            text.push_str(&self.failed_log(job));
        }
        Ok(text)
    }

    fn failed_log(&self, job: &str) -> String {
        match self.run(&["run", "view", "--job", job, "--log-failed"], b"") {
            Ok(log) => format!("\n```\n{}\n```", end_of(&short_lines(&log), LONGEST_LOG)),
            Err(error) => format!("\nIts log cannot be read. {error}"),
        }
    }

    /// The newest first.
    fn runs(&self) -> Result<Vec<Run>, String> {
        let found = self.json(&["run", "list", "--limit", "30", "--json", RUN])?;
        Ok(found.as_array().into_iter().flatten().map(read_run).collect())
    }

    fn read_run(&self, id: u64) -> Result<RunDetails, String> {
        let found = self.json(&["run", "view", &id.to_string(), "--json", &format!("{RUN},jobs")])?;
        Ok(RunDetails { run: read_run(&found), jobs: found["jobs"].as_array().into_iter().flatten().map(read_job).collect() })
    }

    /// The end of what a job printed, or only of its steps that failed.
    fn job_log(&self, job: u64, only_failed: bool) -> Result<String, String> {
        let which = if only_failed { "--log-failed" } else { "--log" };
        let log = self.run(&["run", "view", "--job", &job.to_string(), which], b"")?;
        Ok(end_of(&short_lines(&log), LONGEST_SHOWN_LOG).to_owned())
    }

    fn change_run(&self, id: u64, step: RunStep) -> Result<(), String> {
        let id = &id.to_string();
        let args: &[&str] = match step {
            RunStep::Again => &["run", "rerun", id],
            RunStep::FailedAgain => &["run", "rerun", id, "--failed"],
            RunStep::Cancel => &["run", "cancel", id],
        };
        self.run(args, b"").map(drop)
    }

    /// The jobs of a run that failed, each with the end of its log, as a message for an agent.
    fn run_failures(&self, id: u64) -> Result<String, String> {
        let RunDetails { run, jobs } = self.read_run(id)?;
        if run.state != "failed" {
            return Err("This run has not failed.".to_owned());
        }
        let mut text = format!(
            "The workflow “{}” failed on GitHub Actions, on “{}” at commit {}. Find the reason and fix it. Check first whether this folder has that commit.\n{}",
            run.workflow, run.branch, run.commit, run.url
        );
        // A run also fails when a job was cancelled, such as one that took longer than it may.
        let has_failed = jobs.iter().any(|job| job.part.state == "failed");
        let bad = if has_failed { "failed" } else { "cancelled" };
        for (i, job) in jobs.iter().filter(|job| job.part.state == bad).enumerate() {
            text.push_str(&format!("\n\n{} ({bad})", job.part.name));
            if i < MOST_LOGS {
                text.push_str(&self.failed_log(&job.id.to_string()));
            }
        }
        Ok(text)
    }

    /// What the reviewers wrote and nobody marked as done.
    fn comments(&self) -> Result<String, String> {
        let found = self.pull_request()?.ok_or(NO_PULL_REQUEST)?;
        let (host, owner, name) = parts_of(&found.url).ok_or("GitHub gave an address that cannot be read.")?;
        let (number, query) = (format!("number={}", found.number), format!("query={COMMENTS}"));
        let (owner, name) = (format!("owner={owner}"), format!("name={name}"));
        let args = ["api", "graphql", "--hostname", host, "-F", &number, "-f", &owner, "-f", &name, "-f", &query];
        let comments = read_comments(&self.json(&args)?["data"]["repository"]["pullRequest"]);
        if comments.is_empty() {
            return Err("No comment is open.".to_owned());
        }
        Ok(format!(
            "Reviewers wrote this about pull request #{}. Check each point, and fix what is right.\n\n{}",
            found.number,
            comments.join("\n\n")
        ))
    }

    fn list(&self) -> Result<Vec<Listed>, String> {
        let found = self.json(&["pr", "list", "--limit", "50", "--json", "number,title,author,url"])?;
        Ok(found.as_array().into_iter().flatten().map(read_listed).collect())
    }

    fn issues(&self) -> Result<Vec<Listed>, String> {
        let found = self.json(&["issue", "list", "--limit", "50", "--json", "number,title,author,url"])?;
        Ok(found.as_array().into_iter().flatten().map(read_listed).collect())
    }

    fn items(&self, kind: Kind, which: Which) -> Result<Vec<Item>, String> {
        const FIELDS: &str = "number,title,author,url,state,labels,updatedAt";
        let pulls = format!("{FIELDS},isDraft");
        // The checks make the answer slow, so only those of the user have them.
        let checked = format!("{pulls},statusCheckRollup,reviewDecision,mergeable");
        let list = |fields: &str, more: &[&str]| {
            self.json(&[&[kind.word(), "list", "--limit", "50", "--json", fields], more].concat())
        };
        let read = |found: &Value, why: fn(&Value) -> Option<&'static str>| -> Vec<Item> {
            found.as_array().into_iter().flatten().map(|one| read_item(one, kind, why(one))).collect()
        };
        let state = if which == Which::Closed { "closed" } else { "open" };
        match (kind, which) {
            (Kind::PullRequest, Which::Mine) => {
                // At the same time, because each one takes a second.
                let (reviews, mine) = std::thread::scope(|scope| {
                    let reviews = scope.spawn(|| list(&pulls, &["--search", "review-requested:@me draft:false"]));
                    let mine = list(&checked, &["--author", "@me"]);
                    (reviews.join().unwrap_or_else(|_| Err("GitHub could not be asked.".to_owned())), mine)
                });
                Ok([read(&reviews?, |_| Some("review")), read(&mine?, problem_of)].concat())
            }
            (Kind::PullRequest, _) => Ok(read(&list(&pulls, &["--state", state])?, |_| None)),
            (Kind::Issue, _) => {
                let more: &[&str] = if which == Which::Mine { &["--search", "involves:@me"] } else { &["--state", state] };
                match list(FIELDS, more) {
                    // A repository can have no issues at all.
                    Err(error) if error.contains("disabled issues") => Ok(Vec::new()),
                    found => Ok(read(&found?, |_| None)),
                }
            }
        }
    }

    fn read(&self, kind: Kind, number: u64) -> Result<Details, String> {
        let fields = match kind {
            Kind::PullRequest => format!("{PULL_REQUEST},author,labels,updatedAt,body,comments,reviews,headRefName,additions,deletions,changedFiles"),
            Kind::Issue => "number,title,author,url,state,labels,updatedAt,body,comments".to_owned(),
        };
        self.json(&[kind.word(), "view", &number.to_string(), "--json", &fields]).map(|found| read_details(&found, kind))
    }

    fn comment(&self, kind: Kind, number: u64, body: &str) -> Result<(), String> {
        if body.trim().is_empty() {
            return Err("Write something first.".to_owned());
        }
        self.run(&[kind.word(), "comment", &number.to_string(), "--body-file", "-"], body.as_bytes()).map(drop)
    }

    /// `gh` knows how to get the branch, also from a fork.
    fn check_out(&self, number: u64) -> Result<(), String> {
        self.run_stoppable(&["pr", "checkout", &number.to_string()])
    }

    fn publish(&self, name: &str, is_private: bool) -> Result<(), String> {
        let is_name = !name.is_empty() && !name.starts_with('-') && name.split('/').count() <= 2
            && name.chars().all(|letter| letter.is_ascii_alphanumeric() || "-_./".contains(letter));
        if !is_name {
            return Err("Use letters, digits, “-”, “_” and “.” for the name.".to_owned());
        }
        let who = if is_private { "--private" } else { "--public" };
        self.run_stoppable(&["repo", "create", name, who, "--source", ".", "--remote", "origin", "--push"])
    }
}

/// What `read_pull_request` needs.
const PULL_REQUEST: &str = "number,title,url,state,isDraft,baseRefName,reviewDecision,mergeable,mergeStateStatus,headRefOid,mergedAt,autoMergeRequest,statusCheckRollup";

/// What `read_run` needs.
const RUN: &str = "databaseId,number,displayTitle,workflowName,headBranch,headSha,event,status,conclusion,attempt,startedAt,updatedAt,url";

const NO_PULL_REQUEST: &str = "This branch has no pull request.";

const COMMENTS: &str = "query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) { pullRequest(number: $number) {
    reviews(last: 20) { nodes { state body author { login } } }
    reviewThreads(first: 100) { nodes { isResolved path line comments(first: 20) { nodes { body author { login } } } } }
  } } }";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewPullRequest {
    title: String,
    body: String,
    base: String,
    is_draft: bool,
}

fn words_of<'a>(value: &'a Value, name: &str) -> &'a str {
    value[name].as_str().unwrap_or_default()
}

fn read_pull_request(found: &Value) -> PullRequest {
    PullRequest {
        number: found["number"].as_u64().unwrap_or_default(),
        title: words_of(found, "title").to_owned(),
        url: words_of(found, "url").to_owned(),
        state: words_of(found, "state").to_lowercase(),
        is_draft: found["isDraft"] == true,
        base: words_of(found, "baseRefName").to_owned(),
        review: match words_of(found, "reviewDecision") {
            "APPROVED" => Some("approved"),
            "CHANGES_REQUESTED" => Some("changesRequested"),
            "REVIEW_REQUIRED" => Some("needed"),
            _ => None,
        },
        has_conflicts: found["mergeable"] == "CONFLICTING",
        is_blocked: found["mergeStateStatus"] == "BLOCKED",
        merges_itself: found["autoMergeRequest"].is_object(),
        commit: words_of(found, "headRefOid").to_owned(),
        merged_at: found["mergedAt"].as_str().map(str::to_owned),
        checks: found["statusCheckRollup"].as_array().into_iter().flatten().map(read_check).collect(),
    }
}

/// A check of GitHub, or the older kind that another service reports.
fn read_check(check: &Value) -> Check {
    let result = [words_of(check, "conclusion"), words_of(check, "state")].into_iter().find(|text| !text.is_empty());
    let state = match result {
        Some("SUCCESS") => "passed",
        Some("SKIPPED" | "NEUTRAL" | "STALE") => "skipped",
        None | Some("PENDING" | "EXPECTED") => "running",
        Some(_) => "failed",
    };
    let named = |a, b| [words_of(check, a), words_of(check, b)].into_iter().find(|text| !text.is_empty()).unwrap_or_default().to_owned();
    Check { name: named("name", "context"), state, url: named("detailsUrl", "targetUrl") }
}

/// Of a run, a job or a step: `queued`, `waiting` for somebody, `running`, `passed`, `failed`, `cancelled` or `skipped`.
fn run_state(found: &Value) -> &'static str {
    match (words_of(found, "status"), words_of(found, "conclusion")) {
        ("completed", "success") => "passed",
        ("completed", "skipped" | "neutral" | "stale") => "skipped",
        ("completed", "cancelled") => "cancelled",
        // The other one is a run of a fork that a maintainer has to allow.
        ("waiting", _) | ("completed", "action_required") => "waiting",
        ("completed", _) => "failed",
        ("in_progress", _) => "running",
        _ => "queued",
    }
}

fn read_run(found: &Value) -> Run {
    let count = |name: &str| found[name].as_u64().unwrap_or_default();
    let words = |name: &str| words_of(found, name).to_owned();
    Run {
        id: count("databaseId"),
        number: count("number"),
        title: words("displayTitle"),
        workflow: words("workflowName"),
        branch: words("headBranch"),
        commit: words("headSha"),
        event: words("event"),
        state: run_state(found),
        attempt: count("attempt"),
        started_at: words("startedAt"),
        updated_at: words("updatedAt"),
        url: words("url"),
    }
}

fn read_job(found: &Value) -> Job {
    Job {
        id: found["databaseId"].as_u64().unwrap_or_default(),
        part: read_part(found),
        steps: found["steps"].as_array().into_iter().flatten().map(read_part).collect(),
    }
}

fn read_part(found: &Value) -> Part {
    // `gh` writes the year 1 for what has not happened yet.
    let time = |name: &str| Some(words_of(found, name)).filter(|time| !time.starts_with("0001")).unwrap_or_default().to_owned();
    Part { name: words_of(found, "name").to_owned(), state: run_state(found), started_at: time("startedAt"), ended_at: time("completedAt") }
}

/// The first thing that the author has to do. `None` when others have to act.
fn problem_of(found: &Value) -> Option<&'static str> {
    let read = read_pull_request(found);
    if read.checks.iter().any(|check| check.state == "failed") {
        return Some("failed");
    }
    if read.has_conflicts {
        return Some("conflicts");
    }
    read.review.filter(|review| *review == "changesRequested").map(|_| "changes")
}

fn read_listed(found: &Value) -> Listed {
    Listed {
        number: found["number"].as_u64().unwrap_or_default(),
        title: words_of(found, "title").to_owned(),
        author: words_of(&found["author"], "login").to_owned(),
        url: words_of(found, "url").to_owned(),
    }
}

fn read_item(found: &Value, kind: Kind, why: Option<&'static str>) -> Item {
    let state = if found["isDraft"] == true && found["state"] == "OPEN" { "draft".to_owned() } else { words_of(found, "state").to_lowercase() };
    Item {
        listed: read_listed(found),
        kind: if kind == Kind::Issue { "issue" } else { "pullRequest" },
        state,
        labels: found["labels"].as_array().into_iter().flatten().map(|label| words_of(label, "name").to_owned()).collect(),
        why,
        updated_at: words_of(found, "updatedAt").to_owned(),
    }
}

fn read_details(found: &Value, kind: Kind) -> Details {
    let all = |name: &str| found[name].as_array().cloned().unwrap_or_default();
    let mut remarks: Vec<_> = [all("comments"), all("reviews")].concat().iter().map(read_remark).collect();
    // A review often has only comments on lines, and no words of its own.
    remarks.retain(|remark| !remark.body.is_empty() || remark.verdict.is_some());
    // GitHub writes all times in the same way, so their order is that of the letters.
    remarks.sort_by(|a, b| a.written_at.cmp(&b.written_at));
    let count = |name: &str| found[name].as_u64().unwrap_or_default();
    Details {
        item: read_item(found, kind, None),
        body: words_of(found, "body").trim().to_owned(),
        remarks,
        pull_request: (kind == Kind::PullRequest).then(|| read_pull_request(found)),
        branch: words_of(found, "headRefName").to_owned(),
        additions: count("additions"),
        deletions: count("deletions"),
        files: count("changedFiles"),
    }
}

/// A comment or a review.
fn read_remark(found: &Value) -> Remark {
    Remark {
        author: words_of(&found["author"], "login").to_owned(),
        body: words_of(found, "body").trim().to_owned(),
        verdict: match words_of(found, "state") {
            "APPROVED" => Some("approved"),
            "CHANGES_REQUESTED" => Some("changesRequested"),
            _ => None,
        },
        written_at: [words_of(found, "createdAt"), words_of(found, "submittedAt")].concat(),
    }
}

fn read_comments(found: &Value) -> Vec<String> {
    let said = |comment: &Value| {
        let body = words_of(comment, "body").trim();
        let who = comment["author"]["login"].as_str().unwrap_or("Somebody");
        (!body.is_empty()).then(|| format!("{who} wrote:\n> {}", body.replace('\n', "\n> ")))
    };
    let nodes = |value: &Value| value["nodes"].as_array().cloned().unwrap_or_default();
    let reviews = nodes(&found["reviews"]).into_iter().filter(|review| review["state"] != "DISMISSED").filter_map(|review| said(&review));
    let threads = nodes(&found["reviewThreads"]).into_iter().filter(|thread| thread["isResolved"] != true).filter_map(|thread| {
        let all: Vec<_> = nodes(&thread["comments"]).iter().filter_map(said).collect();
        let line = thread["line"].as_u64().map(|line| format!(", line {line}")).unwrap_or_default();
        (!all.is_empty()).then(|| format!("{}{line}\n{}", words_of(&thread, "path"), all.join("\n")))
    });
    reviews.chain(threads).collect()
}

/// `https://github.com/o/r/actions/runs/1/job/2` is the job 2.
fn job_of(url: &str) -> Option<&str> {
    let job = url.split_once("/job/")?.1.split(['?', '#', '/']).next()?;
    (!job.is_empty() && job.bytes().all(|byte| byte.is_ascii_digit())).then_some(job)
}

/// Each line begins with the job, the step and the time, which say nothing new. Colors and the marks of GitHub go too.
fn short_lines(log: &str) -> String {
    log.lines()
        .map(|line| line.splitn(3, '\t').nth(2).unwrap_or(line))
        .map(|line| line.split_once("Z ").filter(|(time, _)| time.contains('T') && time.len() < 40).map_or(line, |(_, line)| line))
        .filter(|line| *line != "##[endgroup]")
        .map(|line| without_colors(line).replace("##[group]", "").replace("##[error]", "Error: ").replace("##[warning]", "Warning: "))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `ESC [ 31 m` and the like, up to the letter that ends it.
fn without_colors(line: &str) -> String {
    let mut parts = line.split("\u{1b}[");
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let end = part.find(|letter: char| letter.is_ascii_alphabetic()).map_or(part.len(), |at| at + 1);
        text.push_str(&part[end..]);
    }
    text
}

fn end_of(text: &str, longest: usize) -> &str {
    let from = text.len().saturating_sub(longest);
    let from = (from..text.len()).find(|from| text.is_char_boundary(*from)).unwrap_or(0);
    text[from..].trim()
}

/// The host, the owner and the name in `https://github.com/owner/name/pull/1`, or in the address of a server.
pub(super) fn parts_of(address: &str) -> Option<(&str, &str, &str)> {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let rest = rest.split_once('@').map_or(rest, |(_, rest)| rest);
    let (host, path) = rest.split_once(['/', ':'])?;
    // `ssh://git@host:22/owner/name`
    let path = path.split_once('/').filter(|(port, _)| port.bytes().all(|byte| byte.is_ascii_digit())).map_or(path, |(_, path)| path);
    let mut parts = path.trim_start_matches('/').split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    let name = name.strip_suffix(".git").unwrap_or(name);
    (!host.is_empty() && !owner.is_empty() && !name.is_empty()).then_some((host, owner, name))
}

fn address_of(root: &Path, remote: &str) -> Option<String> {
    git::run(root, None, &["remote", "get-url", remote], b"").ok().map(|address| first_line(&address))
}

/// Of the server where the branch goes, if that is GitHub.
fn host_of(root: &Path, branch: Option<&str>) -> Result<Option<String>, String> {
    let Some(remote) = remote::remote_of(root, branch.unwrap_or_default())? else { return Ok(None) };
    // A fork that was checked out has its address in place of a name.
    let address = address_of(root, &remote).unwrap_or(remote);
    let host = parts_of(&address).map(|(host, _, _)| host.to_owned());
    // It becomes a part of a command that the user runs.
    let host = host.filter(|host| host.chars().all(|letter| letter.is_ascii_alphanumeric() || "-.".contains(letter)));
    // A name for SSH can stand for it, such as `github-work`.
    Ok(host.filter(|host| host.contains("github")).map(|host| if host.contains('.') { host } else { "github.com".to_owned() }))
}

/// With its owner when the branch is in a fork.
fn head_of(root: &Path, branch: &str) -> Result<String, String> {
    let remote = remote::remote_of(root, branch)?.unwrap_or_default();
    let owner = |remote: &str| address_of(root, remote).and_then(|address| parts_of(&address).map(|(_, owner, _)| owner.to_owned()));
    Ok(match (owner(&remote), owner("upstream")) {
        (Some(own), Some(original)) if own != original => format!("{own}:{branch}"),
        _ => branch.to_owned(),
    })
}

pub fn look(root: &Path) -> Result<Hub, String> {
    let Some(head) = git::head(root)? else { return Ok(Hub::Elsewhere) };
    let branch = head.branch.as_deref();
    let Some(host) = host_of(root, branch)? else {
        // One without a server can be published, which needs the program too.
        let has_server = remote::remote_of(root, branch.unwrap_or_default())?.is_some();
        return Ok(if has_server || Gh::find(root).is_ok() { Hub::Elsewhere } else { missing() });
    };
    let Ok(gh) = Gh::find(root) else { return Ok(missing()) };
    if head.branch.is_none() {
        return Ok(Hub::Ready { pull_request: None });
    }
    gh.look(&host)
}

fn missing() -> Hub {
    let has_brew = cfg!(target_os = "macos") && environment::find("brew").is_some();
    Hub::Missing { command: has_brew.then_some("brew install gh"), url: "https://cli.github.com" }
}

/// The title and the text that the user can change, without an agent.
pub fn draft(root: &Path, base: Option<String>) -> Result<Draft, String> {
    let branch = git::head(root)?.and_then(|head| head.branch).ok_or("No branch is open.")?;
    let remote = remote::remote_of(root, &branch)?.unwrap_or_default();
    let base = base.or_else(|| remote::default_branch(root, &remote)).unwrap_or_else(|| "main".to_owned());
    let start = remote::base_of(root, &base)?;
    let list = |format: &str| -> Result<String, String> {
        let output = git::run(root, None, &["log", "--no-merges", "--reverse", "--max-count=50", format, &format!("{start}..HEAD")], b"")?;
        Ok(String::from_utf8_lossy(&output).trim().to_owned())
    };
    let subjects = list("--format=- %s")?;
    let one = subjects.lines().count() == 1;
    let title = if one { list("--format=%s")? } else { title_of(&branch) };
    let body = match template(root)? {
        Some(template) => template,
        None if one => list("--format=%b")?,
        None => subjects,
    };
    Ok(Draft { title, body, base })
}

/// `kraken/fix-the-port` is “Fix the port”.
fn title_of(branch: &str) -> String {
    let words = branch.rsplit('/').next().unwrap_or(branch).replace(['-', '_'], " ");
    let mut letters = words.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

/// The one of the repository. A link to a file outside of it does not count.
fn template(root: &Path) -> Result<Option<String>, String> {
    let top = git::top(root)?;
    let Ok(top) = top.canonicalize() else { return Ok(None) };
    let found = [".github", "", "docs"].iter().filter_map(|folder| fs::read_dir(top.join(folder)).ok()).flatten().flatten().find(|file| {
        file.file_name().to_string_lossy().eq_ignore_ascii_case("pull_request_template.md")
    });
    let Some(path) = found.and_then(|file| file.path().canonicalize().ok()).filter(|path| path.starts_with(&top)) else { return Ok(None) };
    if path.metadata().is_ok_and(|details| !details.is_file() || details.len() > LARGEST_TEMPLATE) {
        return Ok(None);
    }
    fs::read_to_string(path).map(Some).map_err(|error| format!("Could not read the template for pull requests: {error}"))
}

/// What the branch adds to its base, for an agent that writes the text.
pub fn work(root: &Path, base: &str) -> Result<Work, String> {
    let start = remote::base_of(root, base)?;
    let text = |args: &[&str]| git::run(root, None, args, b"").map(|output| String::from_utf8_lossy(&output).into_owned());
    let range = format!("{start}...HEAD");
    let commits = text(&["log", "--no-merges", "--max-count=50", "--format=%s%n%b", &format!("{start}..HEAD")])?;
    if commits.trim().is_empty() {
        return Err(format!("The branch has no commit that “{base}” does not have."));
    }
    use super::publish::{LARGEST_DIFF, LARGEST_SUMMARY, cut};
    Ok(Work {
        commits: cut(commits, LARGEST_SUMMARY),
        summary: cut(text(&["diff", "--no-ext-diff", "--no-textconv", "--no-color", "--stat", &range])?, LARGEST_SUMMARY),
        patch: cut(text(&["diff", "--no-ext-diff", "--no-textconv", "--no-color", "--minimal", &range])?, LARGEST_DIFF),
        template: template(root)?,
    })
}

pub fn create(root: &Path, branch: &str, new: &NewPullRequest) -> Result<PullRequest, String> {
    if new.title.trim().is_empty() {
        return Err("Write a title for the pull request.".to_owned());
    }
    expect_branch(root, branch)?;
    git::check_branch(root, &new.base)?;
    if branch == new.base {
        return Err(format!("The branch “{branch}” cannot be merged into itself. Make a new branch first."));
    }
    Gh::find(root)?.create(branch, new)
}

/// A folder of its own with the branch of the pull request, or the one that already has it.
fn check_out(gh: Gh, home: &Path, number: u64) -> Result<Worktree, String> {
    let root = &gh.root.clone();
    let found = gh.json(&["pr", "view", &number.to_string(), "--json", "headRefName,isCrossRepository"])?;
    if found["isCrossRepository"] == false
        && let Some(open) = worktrees::find(root, home, words_of(&found, "headRefName"))?
    {
        return Ok(open);
    }
    worktrees::add_empty(root, home, &format!("pull-request-{number}"), |folder| {
        Gh { program: gh.program, root: folder.to_owned() }.check_out(number)
    })
}

/// The command that gets `address` into `place`. `true` when it is `gh`, which knows the user's login.
pub(super) fn clone_command(address: &str, host: &str, place: &Path, home: &Path) -> (Command, bool) {
    if host == "github.com"
        && let Ok(gh) = Gh::find(home)
    {
        let place = place.to_string_lossy();
        // `--progress` makes Git print how far it is, even though its output is not a terminal.
        return (gh.command(&["repo", "clone", address, &place, "--", "--progress"]), true);
    }
    (git_clone_command(address, place, home), false)
}

/// Git alone, for a public repository when `gh` has no login.
pub(super) fn git_clone_command(address: &str, place: &Path, home: &Path) -> Command {
    let mut command = plain_command(&environment::find("git").unwrap_or_else(|| "git".into()), home);
    // Others can start programs.
    command.env("GIT_ALLOW_PROTOCOL", "https:ssh").args(["clone", "--progress", "--", address, &place.to_string_lossy()]);
    command
}

pub(super) const BAD_ADDRESS: &str =
    "Enter the address of a repository, such as “owner/name” or “https://github.com/owner/name”.";

pub(super) fn full_address(address: &str) -> Result<String, String> {
    let address = address.trim();
    if address.starts_with('-') || address.contains(char::is_whitespace) {
        return Err(BAD_ADDRESS.to_owned());
    }
    if let Some((scheme, rest)) = address.split_once("://") {
        let user = rest.split('/').next().and_then(|start| start.split_once('@')).map(|(user, _)| user);
        if user.is_some_and(|user| user.contains(':')) || (scheme == "https" && user.is_some()) {
            return Err("Leave the password out of the address. Git asks your system for it.".to_owned());
        }
        return if ["https", "ssh"].contains(&scheme) { Ok(address.to_owned()) } else { Err(BAD_ADDRESS.to_owned()) };
    }
    if address.contains("::") {
        return Err(BAD_ADDRESS.to_owned());
    }
    if address.contains('@') {
        return Ok(address.to_owned()); // `git@host:owner/name`
    }
    match address.split('/').collect::<Vec<_>>()[..] {
        [owner, name] if !owner.is_empty() && !name.is_empty() => Ok(format!("https://github.com/{address}")),
        [host, _, _] if host.contains('.') => Ok(format!("https://{address}")),
        _ => Err(BAD_ADDRESS.to_owned()),
    }
}

/// One of the user, to clone it.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    name: String,
    description: String,
    is_private: bool,
    pushed_at: String,
}

/// Also those of their organizations.
fn repositories(gh: &Gh) -> Result<Option<Vec<Repository>>, String> {
    match gh.json(&["api", "user/repos?sort=pushed&per_page=100"]) {
        Ok(found) => Ok(Some(found.as_array().into_iter().flatten().map(read_repository).collect())),
        Err(error) if error.contains("gh auth login") || error.contains("authentication token") => Ok(None),
        Err(error) => Err(error),
    }
}

fn read_repository(found: &Value) -> Repository {
    Repository {
        name: words_of(found, "full_name").to_owned(),
        description: words_of(found, "description").to_owned(),
        is_private: found["private"] == true,
        pushed_at: words_of(found, "pushed_at").to_owned(),
    }
}

/// None without the program or a login.
#[tauri::command]
pub async fn github_repositories() -> Result<Option<Vec<Repository>>, String> {
    tauri::async_runtime::spawn_blocking(|| match Gh::find(&std::env::temp_dir()) {
        Ok(gh) => repositories(&gh),
        Err(_) => Ok(None),
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The repositories on GitHub that a project belongs to, each as `owner/name`. More than one for a fork.
fn names_of(root: &Path) -> Result<Vec<String>, String> {
    let remotes = String::from_utf8_lossy(&git::run(root, None, &["remote"], b"")?).into_owned();
    let mut names: Vec<String> = remotes
        .lines()
        .filter_map(|remote| {
            let address = address_of(root, remote)?;
            let (host, owner, name) = parts_of(&address)?;
            host.contains("github").then(|| format!("{owner}/{name}"))
        })
        .collect();
    names.sort();
    names.dedup();
    Ok(names)
}

/// Empty when it is not on GitHub.
#[tauri::command]
pub async fn github_names(projects: State<'_, Projects>, project: String) -> Result<Vec<String>, String> {
    with_root(projects, project, |root| if git::head(root)?.is_some() { names_of(root) } else { Ok(Vec::new()) }).await
}

#[tauri::command]
pub async fn github_look(projects: State<'_, Projects>, project: String) -> Result<Hub, String> {
    with_root(projects, project, look).await
}

#[tauri::command]
pub async fn github_draft(projects: State<'_, Projects>, project: String, base: Option<String>) -> Result<Draft, String> {
    with_root(projects, project, move |root| draft(root, base)).await
}

#[tauri::command]
pub async fn github_create(
    projects: State<'_, Projects>,
    project: String,
    branch: String,
    pull_request: NewPullRequest,
) -> Result<PullRequest, String> {
    with_root(projects, project, move |root| create(root, &branch, &pull_request)).await
}

#[tauri::command]
pub async fn github_methods(projects: State<'_, Projects>, project: String) -> Result<Vec<Method>, String> {
    with_root(projects, project, |root| Gh::find(root)?.methods()).await
}

#[tauri::command]
pub async fn github_merge(
    projects: State<'_, Projects>,
    project: String,
    number: u64,
    method: Method,
    commit: String,
    later: bool,
) -> Result<(), String> {
    with_root(projects, project, move |root| Gh::find(root)?.merge(number, method, &commit, later)).await
}

/// What can be done with a pull request, apart from a merge.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Ready,
    Draft,
    Close,
    Reopen,
    /// GitHub does not merge it by itself any more.
    Wait,
}

#[tauri::command]
pub async fn github_change(projects: State<'_, Projects>, project: String, number: u64, step: Step) -> Result<(), String> {
    with_root(projects, project, move |root| Gh::find(root)?.change(number, step)).await
}

#[tauri::command]
pub async fn github_failures(projects: State<'_, Projects>, project: String) -> Result<String, String> {
    with_root(projects, project, |root| Gh::find(root)?.failures()).await
}

#[tauri::command]
pub async fn github_comments(projects: State<'_, Projects>, project: String) -> Result<String, String> {
    with_root(projects, project, |root| Gh::find(root)?.comments()).await
}

#[tauri::command]
pub async fn github_pull_requests(projects: State<'_, Projects>, project: String) -> Result<Vec<Listed>, String> {
    with_root(projects, project, |root| Gh::find(root)?.list()).await
}

/// None when the repository is not on GitHub, or the program is not there.
#[tauri::command]
pub async fn github_issues(projects: State<'_, Projects>, project: String) -> Result<Vec<Listed>, String> {
    with_root(projects, project, |root| match host_of(root, None)? {
        Some(_) if environment::find("gh").is_some() => Gh::find(root)?.issues(),
        _ => Ok(Vec::new()),
    })
    .await
}

/// Empty when the repository is not on GitHub.
#[tauri::command]
pub async fn github_items(projects: State<'_, Projects>, project: String, kind: Kind, which: Which) -> Result<Vec<Item>, String> {
    with_root(projects, project, move |root| match host_of(root, None)? {
        Some(_) => Gh::find(root)?.items(kind, which),
        None => Ok(Vec::new()),
    })
    .await
}

#[tauri::command]
pub async fn github_read(projects: State<'_, Projects>, project: String, kind: Kind, number: u64) -> Result<Details, String> {
    with_root(projects, project, move |root| Gh::find(root)?.read(kind, number)).await
}

/// Empty when the repository is not on GitHub.
#[tauri::command]
pub async fn github_runs(projects: State<'_, Projects>, project: String) -> Result<Vec<Run>, String> {
    with_root(projects, project, |root| match host_of(root, None)? {
        Some(_) => Gh::find(root)?.runs(),
        None => Ok(Vec::new()),
    })
    .await
}

#[tauri::command]
pub async fn github_run(projects: State<'_, Projects>, project: String, id: u64) -> Result<RunDetails, String> {
    with_root(projects, project, move |root| Gh::find(root)?.read_run(id)).await
}

#[tauri::command]
pub async fn github_job_log(projects: State<'_, Projects>, project: String, job: u64, only_failed: bool) -> Result<String, String> {
    with_root(projects, project, move |root| Gh::find(root)?.job_log(job, only_failed)).await
}

/// At the click of the user.
#[tauri::command]
pub async fn github_change_run(projects: State<'_, Projects>, project: String, id: u64, step: RunStep) -> Result<(), String> {
    with_root(projects, project, move |root| Gh::find(root)?.change_run(id, step)).await
}

#[tauri::command]
pub async fn github_run_failures(projects: State<'_, Projects>, project: String, id: u64) -> Result<String, String> {
    with_root(projects, project, move |root| Gh::find(root)?.run_failures(id)).await
}

/// In the name of the user, at their click.
#[tauri::command]
pub async fn github_comment(
    projects: State<'_, Projects>,
    project: String,
    kind: Kind,
    number: u64,
    body: String,
) -> Result<(), String> {
    with_root(projects, project, move |root| Gh::find(root)?.comment(kind, number, &body)).await
}

#[tauri::command]
pub async fn github_check_out(
    app: AppHandle,
    projects: State<'_, Projects>,
    project: String,
    number: u64,
) -> Result<Worktree, String> {
    let (home, config) = (projects.worktrees()?, config_folder(&app)?);
    let key = format!("{project}#{number}");
    let made = with_root(projects.clone(), project, move |root| {
        let mut made = program::stoppable(&key, || check_out(Gh::find(root)?, &home, number))?;
        worktrees::prepare(root, &mut made, worktrees::setup_of(&config, root));
        worktrees::hold_command(&mut made);
        Ok(made)
    })
    .await?;
    // Anybody can open a pull request, with settings that start programs.
    if made.is_new {
        let folder = projects.root(&made.path)?;
        projects.forget_trust(&folder)?;
        projects.doubt(&app, folder)?;
    }
    Ok(made)
}

#[tauri::command]
pub async fn github_publish(projects: State<'_, Projects>, project: String, name: String, is_private: bool) -> Result<(), String> {
    let key = project.clone();
    with_root(projects, project, move |root| {
        let top = git::top(root)?;
        program::stoppable(&key, || Gh::find(&top)?.publish(&name, is_private))
    })
    .await
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use serde_json::json;

    use super::{super::remote::tests::Pair, *};

    /// Stands in for `gh`. It writes down what it was asked, and answers with a file.
    fn fake(pair: &Pair, script: &str) -> Gh {
        let program = pair.server.join("gh");
        fs::write(&program, format!("#!/bin/sh\ncd '{}'\necho \"$@\" >> asked\n{script}\n", pair.server.display())).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        Gh { program, root: pair.repo.root() }
    }

    fn asked(pair: &Pair) -> String {
        fs::read_to_string(pair.server.join("asked")).unwrap_or_default()
    }

    fn found() -> Value {
        json!({
            "number": 12, "title": "Add it", "url": "https://github.com/o/r/pull/12", "state": "OPEN", "isDraft": false,
            "baseRefName": "main", "reviewDecision": "CHANGES_REQUESTED", "mergeable": "MERGEABLE", "mergeStateStatus": "BLOCKED",
            "headRefOid": "a".repeat(40),
            "statusCheckRollup": [
                { "name": "test", "status": "COMPLETED", "conclusion": "FAILURE", "detailsUrl": "https://github.com/o/r/actions/runs/1/job/22" },
                { "name": "lint", "status": "IN_PROGRESS", "conclusion": "", "detailsUrl": "" },
                { "context": "deploy", "state": "SUCCESS", "targetUrl": "https://deploy.test" },
            ],
        })
    }

    #[test]
    fn reads_a_pull_request_and_its_checks() {
        let read = read_pull_request(&found());
        assert_eq!((read.number, read.state.as_str(), read.review), (12, "open", Some("changesRequested")));
        assert!(read.is_blocked && !read.has_conflicts);
        assert_eq!(read.merged_at, None);
        let mut merged = found();
        (merged["state"], merged["mergedAt"]) = (json!("MERGED"), json!("2026-01-03T00:00:00Z"));
        let merged = read_pull_request(&merged);
        assert_eq!((merged.state.as_str(), merged.merged_at.as_deref()), ("merged", Some("2026-01-03T00:00:00Z")));
        let states: Vec<_> = read.checks.iter().map(|check| (check.name.as_str(), check.state)).collect();
        assert_eq!(states, [("test", "failed"), ("lint", "running"), ("deploy", "passed")]);
    }

    #[test]
    fn lists_what_waits_for_the_user() {
        let pair = Pair::new("gh-items");
        let gh = fake(&pair, r#"case "$*" in
            *review-requested*) echo '[{"number":1,"title":"Look","author":{"login":"ann"},"url":"u","state":"OPEN","updatedAt":"t"}]';;
            pr*--author*) cat mine;;
            pr*) echo '[{"number":2,"state":"OPEN","isDraft":true,"labels":[{"name":"bug"}]},{"number":3,"state":"MERGED"}]';;
            *) echo "the 'o/r' repository has disabled issues" >&2; exit 1;;
        esac"#);
        let mut fine = found();
        (fine["statusCheckRollup"], fine["reviewDecision"]) = (json!([]), json!("REVIEW_REQUIRED"));
        let mut conflicts = fine.clone();
        conflicts["mergeable"] = json!("CONFLICTING");
        let mut changes = fine.clone();
        changes["reviewDecision"] = json!("CHANGES_REQUESTED");
        fs::write(pair.server.join("mine"), json!([found(), fine, conflicts, changes]).to_string()).unwrap();
        let whys: Vec<_> = gh.items(Kind::PullRequest, Which::Mine).unwrap().iter().map(|one| (one.listed.number, one.why)).collect();
        assert_eq!(whys, [(1, Some("review")), (12, Some("failed")), (12, None), (12, Some("conflicts")), (12, Some("changes"))]);
        let closed = gh.items(Kind::PullRequest, Which::Closed).unwrap();
        assert_eq!((closed[0].state.as_str(), closed[0].labels[0].as_str(), closed[1].state.as_str()), ("draft", "bug", "merged"));
        assert!(asked(&pair).contains("--state closed"));
        assert_eq!(gh.items(Kind::Issue, Which::Mine), Ok(Vec::new()));
    }

    #[test]
    fn reads_one_with_its_remarks_and_comments_on_it() {
        let pair = Pair::new("gh-read");
        let mut one = found();
        (one["body"], one["headRefName"], one["additions"]) = (json!("Why\r\n"), json!("port"), json!(5));
        one["comments"] = json!([{ "author": { "login": "bo" }, "body": "Later", "createdAt": "2026-01-03T00:00:00Z" }]);
        one["reviews"] = json!([
            { "author": { "login": "ann" }, "body": "", "state": "APPROVED", "submittedAt": "2026-01-02T00:00:00Z" },
            { "author": { "login": "ann" }, "body": "", "state": "COMMENTED", "submittedAt": "2026-01-01T00:00:00Z" },
        ]);
        fs::write(pair.server.join("one"), one.to_string()).unwrap();
        let gh = fake(&pair, r#"case "$2" in view) cat one;; comment) cat > said;; esac"#);
        let read = gh.read(Kind::PullRequest, 12).unwrap();
        assert_eq!((read.body.as_str(), read.branch.as_str(), read.additions), ("Why", "port", 5));
        let remarks: Vec<_> = read.remarks.iter().map(|remark| (remark.author.as_str(), remark.verdict)).collect();
        assert_eq!(remarks, [("ann", Some("approved")), ("bo", None)]);
        assert!(gh.read(Kind::Issue, 12).unwrap().pull_request.is_none());

        assert!(gh.comment(Kind::Issue, 7, " \n").is_err());
        gh.comment(Kind::Issue, 7, "--web `x`").unwrap();
        assert_eq!(fs::read_to_string(pair.server.join("said")).unwrap(), "--web `x`");
        assert!(asked(&pair).ends_with("issue comment 7 --body-file -\n"));
    }

    #[test]
    fn knows_the_parts_of_every_address() {
        for address in [
            "https://github.com/o/r.git",
            "https://user:secret@github.com/o/r",
            "git@github.com:o/r.git",
            "ssh://git@github.com:22/o/r.git",
            "https://github.com/o/r/pull/12",
        ] {
            assert_eq!(parts_of(address), Some(("github.com", "o", "r")), "{address}");
        }
        assert_eq!(parts_of("/a/folder"), None);
        assert_eq!(job_of("https://github.com/o/r/actions/runs/1/job/22?pr=1"), Some("22"));
        assert_eq!(job_of("https://ci.test/job/--web"), None);
    }

    #[test]
    fn takes_only_safe_addresses() {
        assert_eq!(full_address(" o/r ").unwrap(), "https://github.com/o/r");
        assert_eq!(full_address("github.com/o/r").unwrap(), "https://github.com/o/r");
        assert_eq!(full_address("git@github.com:o/r.git").unwrap(), "git@github.com:o/r.git");
        for address in ["", "r", "--upload-pack=x", "ext::sh -c x", "ext::x@y", "file:///etc", "http://h/o/r", "https://u:p@h/o/r", "https://token@h/o/r"] {
            assert!(full_address(address).is_err(), "{address}");
        }
    }

    #[test]
    fn makes_one_and_takes_an_open_one_again() {
        let pair = Pair::new("gh-create");
        let new = || NewPullRequest { title: "T".into(), body: "from the page".into(), base: "main".into(), is_draft: true };
        let gh = fake(&pair, r#"case "$1 $2" in
            "pr create") cat > body; touch made;;
            "pr view") [ -f made ] && cat found || { echo 'no pull requests found for branch "x"' >&2; exit 1; };;
        esac"#);
        fs::write(pair.server.join("found"), found().to_string()).unwrap();
        assert_eq!(gh.create("x", &new()).unwrap().number, 12);
        assert_eq!(fs::read_to_string(pair.server.join("body")).unwrap(), "from the page");
        assert!(asked(&pair).contains("pr create --title T --base main --head x --body-file - --draft"));
        gh.create("x", &new()).unwrap();
        assert_eq!(asked(&pair).matches("pr create").count(), 1);

        gh.merge(12, Method::Squash, &"a".repeat(40), false).unwrap();
        gh.merge(12, Method::Rebase, &"a".repeat(40), true).unwrap();
        assert!(asked(&pair).contains("--rebase") && asked(&pair).contains("--auto"));
        for (step, words) in [
            (Step::Ready, "pr ready 12"),
            (Step::Draft, "pr ready 12 --undo"),
            (Step::Close, "pr close 12"),
            (Step::Reopen, "pr reopen 12"),
            (Step::Wait, "pr merge 12 --disable-auto"),
        ] {
            gh.change(12, step).unwrap();
            assert!(asked(&pair).lines().any(|line| line.trim() == words), "{words}: {}", asked(&pair));
        }
        assert!(asked(&pair).contains(&format!("pr merge 12 --squash --match-head-commit {}", "a".repeat(40))));
        assert!(gh.publish("--web", true).is_err() && gh.publish("a b", true).is_err());
        gh.publish("o/new", true).unwrap();
        assert!(asked(&pair).contains("repo create o/new --private --source . --remote origin --push"));
    }

    #[test]
    fn says_how_to_sign_in() {
        let pair = Pair::new("gh-login");
        let gh = fake(&pair, "echo 'To get started with GitHub CLI, please run:  gh auth login' >&2; exit 4");
        assert_eq!(gh.look("github.com").unwrap(), Hub::SignedOut { command: "gh auth login --hostname github.com".into() });
        assert_eq!(look(&pair.repo.root()).unwrap(), Hub::Elsewhere, "the server is a folder");
    }

    #[test]
    fn lists_the_repositories_of_the_user() {
        let pair = Pair::new("gh-repositories");
        let gh = fake(&pair, r#"echo '[{"full_name":"o/r","description":null,"private":true,"pushed_at":"2026-01-31T12:00:00Z"}]'"#);
        let one = Repository { name: "o/r".into(), description: String::new(), is_private: true, pushed_at: "2026-01-31T12:00:00Z".into() };
        assert_eq!(repositories(&gh).unwrap(), Some(vec![one]));
        let signed_out = fake(&pair, "echo 'please run:  gh auth login' >&2; exit 4");
        assert_eq!(repositories(&signed_out).unwrap(), None);
    }

    #[test]
    fn brings_failures_and_open_comments() {
        let pair = Pair::new("gh-text");
        let gh = fake(&pair, r#"case "$1 $2" in
            "pr view") cat found;;
            "run view") printf 'test\tRun tests\t2026-01-01T00:00:00.0000000Z expected 1, got 2\n';;
            "api graphql") cat comments;;
        esac"#);
        fs::write(pair.server.join("found"), found().to_string()).unwrap();
        let comments = json!({ "data": { "repository": { "pullRequest": {
            "reviews": { "nodes": [{ "state": "CHANGES_REQUESTED", "body": "Please test it", "author": { "login": "ann" } }] },
            "reviewThreads": { "nodes": [
                { "isResolved": true, "path": "old.rs", "line": 1, "comments": { "nodes": [{ "body": "done" }] } },
                { "isResolved": false, "path": "a.rs", "line": 7, "comments": { "nodes": [{ "body": "Why?\nSay it", "author": { "login": "bo" } }] } },
            ] },
        } } } });
        fs::write(pair.server.join("comments"), comments.to_string()).unwrap();
        let failures = gh.failures().unwrap();
        assert!(failures.contains("```\nexpected 1, got 2\n```"), "{failures}");
        assert!(asked(&pair).contains("run view --job 22 --log-failed"));
        let comments = gh.comments().unwrap();
        assert!(comments.contains("ann wrote:\n> Please test it") && comments.contains("a.rs, line 7\nbo wrote:\n> Why?\n> Say it"));
        assert!(!comments.contains("old.rs"));
    }

    #[test]
    fn shows_a_run_and_brings_what_failed_in_it() {
        let pair = Pair::new("gh-runs");
        let gh = fake(&pair, r###"case "$*" in
            "run list"*) echo "[$(cat run)]";;
            *--log*) printf 'test\tRun\t2026-01-01T00:00:00.0000000Z ##[group]cargo test\ntest\tRun\t2026-01-01T00:00:00.0000000Z ##[endgroup]\ntest\tRun\t2026-01-01T00:00:00.0000000Z \033[31mbad\033[0m\tone\ntest\tRun\t2026-01-01T00:00:00.0000000Z ##[error]exit 1\n';;
            "run view"*) cat run;;
        esac"###);
        let part = |name: &str, status: &str, conclusion: &str, start: &str| json!({
            "databaseId": 22, "name": name, "status": status, "conclusion": conclusion, "startedAt": start, "completedAt": "0001-01-01T00:00:00Z",
        });
        let mut run = part("", "completed", "failure", "2026-01-01T00:00:00Z");
        run["databaseId"] = json!(7);
        run["workflowName"] = json!("Build");
        run["headBranch"] = json!("main");
        run["headSha"] = json!("abc");
        let mut job = part("test", "completed", "timed_out", "2026-01-01T00:00:00Z");
        job["steps"] = json!([part("Set up", "completed", "success", ""), part("Clean", "in_progress", "", ""), part("End", "pending", "", "0001-01-01T00:00:00Z")]);
        run["jobs"] = json!([job, part("lint", "completed", "cancelled", "")]);
        fs::write(pair.server.join("run"), run.to_string()).unwrap();

        let listed = gh.runs().unwrap();
        assert_eq!((listed[0].id, listed[0].state, listed[0].workflow.as_str()), (7, "failed", "Build"));
        let details = gh.read_run(7).unwrap();
        assert_eq!((details.jobs[0].part.state, details.jobs[1].part.state), ("failed", "cancelled"));
        assert_eq!(details.jobs[0].part.ended_at, "", "it has not ended");
        assert_eq!(details.jobs[0].steps.iter().map(|step| step.state).collect::<Vec<_>>(), ["passed", "running", "queued"]);
        assert_eq!(gh.job_log(22, false).unwrap(), "cargo test\nbad\tone\nError: exit 1");
        let text = gh.run_failures(7).unwrap();
        assert!(text.contains("“Build” failed") && text.contains("at commit abc") && text.contains("\n\ntest (failed)\n```\ncargo test"), "{text}");
        assert!(!text.contains("lint"));
        gh.change_run(7, RunStep::FailedAgain).unwrap();
        gh.change_run(7, RunStep::Cancel).unwrap();
        assert!(asked(&pair).ends_with("run rerun 7 --failed\nrun cancel 7\n"));
    }

    #[test]
    fn drafts_from_the_commits_and_the_template() {
        let pair = Pair::new("gh-draft");
        let root = pair.repo.root();
        pair.repo.git(&["switch", "-qc", "kraken/fix-the-port"]);
        pair.commit_here("1\n");
        let expected = Draft { title: "x".into(), body: String::new(), base: "main".into() };
        assert_eq!(draft(&root, None).unwrap(), expected);
        pair.commit_here("2\n");
        let two = draft(&root, None).unwrap();
        assert_eq!((two.title.as_str(), two.body.as_str()), ("Fix the port", "- x\n- x"));
        fs::create_dir(pair.repo.0.join(".github")).unwrap();
        pair.repo.write(".github/PULL_REQUEST_TEMPLATE.md", "## What\n");
        assert_eq!(draft(&root, None).unwrap().body, "## What\n");
        let work = work(&root, "main").unwrap();
        assert!(work.patch.contains("+2") && work.template.is_some());
        assert!(super::work(&root, "--output=x").is_err());
    }

    #[test]
    fn a_branch_that_is_open_is_not_opened_twice() {
        let pair = Pair::new("gh-open");
        let root = pair.repo.root();
        let (home, other) = (pair.server.join("worktrees"), pair.server.join("other"));
        let check_out = |name: &str| {
            let answer = format!("echo '{{\"headRefName\":\"{name}\",\"isCrossRepository\":false}}'");
            super::check_out(fake(&pair, &answer), &home, 12)
        };
        let path = |made: Worktree| serde_json::to_value(&made).unwrap()["path"].as_str().unwrap().to_owned();
        assert_eq!(path(check_out("main").unwrap()), root.to_string_lossy(), "the project itself");
        pair.repo.git(&["worktree", "add", "-q", "-b", "elsewhere", &other.to_string_lossy()]);
        assert!(check_out("elsewhere").unwrap_err().contains("other. Open that folder"));
        let own = worktrees::add(&root, &home, "own", "main").unwrap();
        let expected = path(own);
        assert_eq!(path(check_out("kraken/own").unwrap()), expected);
        assert!(!asked(&pair).contains("pr checkout"));
    }

    #[test]
    fn a_failed_checkout_leaves_no_worktree() {
        let pair = Pair::new("gh-checkout");
        let root = pair.repo.root();
        let home = pair.server.join("worktrees");
        let out = |folder: &Path| Command::new("git").current_dir(folder).args(["switch", "-qc", "theirs"]).status().map(drop).map_err(|e| e.to_string());
        let made = worktrees::add_empty(&root, &home, "pull-request-12", out).unwrap();
        assert_eq!(serde_json::to_value(&made).unwrap()["branch"], "theirs");
        let error = worktrees::add_empty(&root, &home, "pull-request-13", |_| Err("no".into())).unwrap_err();
        assert_eq!(error, "no");
        assert_eq!(pair.repo.git(&["worktree", "list"]).lines().count(), 2);
    }
}
