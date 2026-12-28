//! What an agent can do in the app itself: draw, take notes, show something to the user, and prepare a command.
//! The page does the work, because the drawings, the sidebar and the terminals are there. Rust checks and waits.
//! None of these tools asks the user, so none may run or change anything outside `.kraken`. Those of
//! `app_tasks.rs` run commands, and ask by themselves.

use std::{sync::mpsc::RecvTimeoutError, time::Duration};

use serde_json::{Value, json};

use super::{app_tasks, protocol::{Event, Prompt, text}, team::Team};

pub const DRAW: &str = "app_draw";
pub const READ_DRAWING: &str = "app_read_drawing";
pub const READ_NOTES: &str = "app_read_notes";
pub const ADD_NOTES: &str = "app_add_notes";
pub const SHOW: &str = "app_show";
pub const OPEN_TERMINAL: &str = "app_open_terminal";
pub const READ_TERMINAL: &str = "app_read_terminal";
pub const ALL: [&str; 7] = [DRAW, READ_DRAWING, READ_NOTES, ADD_NOTES, SHOW, OPEN_TERMINAL, READ_TERMINAL];

/// Shorter than any agent waits for a tool.
const PATIENCE: Duration = Duration::from_secs(30);
const LONGEST_COMMAND: usize = 4000;

/// An agent knows its own tools, and forgets those of an app. So the first message names them.
/// False when the prompt cannot hold the note, so that the next one gets it.
pub fn add_note(prompt: &mut Prompt, has_browser: bool) -> bool {
    // The text after a command is its argument.
    if prompt.command.is_some() {
        return false;
    }
    let browser = if has_browser {
        "\n- The tools of the server “browser” control a browser that the user can watch in this chat. \
         Use them to look at a page, to test it and to take pictures of it."
    } else {
        ""
    };
    prompt.text.push_str(&format!(
        "\n\n<krakencode_note>\nThis note is from the app, not from the user. Do not mention it. \
         You work in KrakenCode, a desktop app with drawings, terminals, a browser, an editor, a scratchpad and a sidebar beside this chat. \
         The tools of the server “krakencode” use them. Prefer them when they fit:\n\
         - {DRAW} makes and changes the diagrams of the project, such as an architecture, a flow or a data model. \
         Its arrows are attached to the shapes. Never write .opendraw files by hand. {READ_DRAWING} reads one, also one that the user drew.\n\
         - {READ_NOTES} reads the scratchpad, where the user keeps notes and to-dos of the project. \
         {ADD_NOTES} adds to it, when the user wants something kept there.\n\
         - {SHOW} opens a file, a drawing, the changes or a page of localhost beside the chat, when the user should look at it.\n\
         - {OPEN_TERMINAL} writes a command in a terminal for the user, who runs it. Use it for what only the user can do, \
         such as a login or a password. {READ_TERMINAL} reads what it printed.\n\
         - {} runs a command for you in a terminal that the user sees. For what goes on for long or stays, such as a server, \
         a watcher or a long build, use it and not your own background commands: you are told when it ends. {} reads it, \
         {} stops it. Run short commands yourself.{browser}\n\
         </krakencode_note>",
        app_tasks::RUN,
        app_tasks::READ,
        app_tasks::STOP,
    ));
    true
}

/// The user chose in the settings to see the architecture before it is built, or not any more. False as above.
pub fn add_drawing_note(prompt: &mut Prompt) -> bool {
    if prompt.command.is_some() {
        return false;
    }
    let note = if prompt.draws_first {
        format!(
            "The user wants to know and trust the system before it is built. So when a task adds or changes a part of it, \
             such as a feature, a service, a data model or a flow, plan it in the drawings first:\n\
             1. Read the code that it is about, and the drawing “Architecture” with {READ_DRAWING}. If there is none, \
             draw the system as it is now with {DRAW}.\n\
             2. Before you edit a file, change that drawing to how the system will be: green for what is new, orange for what changes. \
             When a flow or a data model needs more detail, give it a drawing of its own, named after it.\n\
             3. Tell the plan in a few sentences: what each new part is responsible for, why it is made this way, \
             where the data goes, and what must be secure. Ask when a decision is the user's. Otherwise go on and build it.\n\
             4. When it is built, make the drawing match the code, in its usual colors.\n\
             Draw what runs or keeps data, not each file: about 5 to 15 shapes, each with its name and in a few words what it does. \
             Group them by color, and write on each arrow what goes along it. Keep the ids and the places that are there.\n\
             Skip this for questions, small fixes and changes that leave the architecture as it is."
        )
    } else {
        "The user turned off the setting to draw the architecture first. Draw only when it is asked for.".to_owned()
    };
    prompt.text.push_str(&format!(
        "\n\n<krakencode_note>\nThis note is from the app, not from the user. Do not mention it. {note}\n</krakencode_note>"
    ));
    true
}

pub fn list() -> Vec<Value> {
    let text = |description: &str| json!({ "type": "string", "description": description });
    let number = |description: &str| json!({ "type": "number", "description": description });
    let color = json!({ "type": "string", "enum": ["gray", "red", "pink", "violet", "blue", "cyan", "teal", "green", "yellow", "orange"] });
    let shape = json!({
        "type": "object",
        "properties": {
            "id": text("A short name that you choose, such as “api”. A known id changes that shape, and what you leave out stays."),
            "kind": { "type": "string", "enum": ["rectangle", "ellipse", "diamond", "stickynote", "text"], "description": "A rectangle when you leave it out." },
            "text": text("The words in it. The shape gets the size that they need."),
            "color": color,
            "x": number("Leave out x and y, and the shape gets a good place by itself."),
            "y": number("Goes down."),
            "width": number("Leave it out for the size of the text."),
            "height": number("Leave it out for the size of the text."),
        },
        "required": ["id"],
        "additionalProperties": false,
    });
    let arrow = json!({
        "type": "object",
        "properties": {
            "id": text("Leave it out for “from-to-to”, such as “web-to-api”."),
            "from": text("The id of a shape."),
            "to": text("The id of a shape."),
            "text": text("Few words beside the arrow."),
            "color": color,
            "dashed": { "type": "boolean" },
            "heads": { "type": "string", "enum": ["end", "both", "none"] },
        },
        "required": ["from", "to"],
        "additionalProperties": false,
    });
    vec![
        json!({
            "name": DRAW,
            "description": "Draws in a drawing of the project, and shows it to the user. Say which shapes there are and what is connected. \
                The app finds the places and attaches the arrows, so that they follow the shapes. \
                It makes the drawing when there is none with this name, and otherwise changes only what you name.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": text("The name of the drawing, such as “Architecture”."),
                    "shapes": { "type": "array", "items": shape },
                    "arrows": { "type": "array", "items": arrow },
                    "remove": { "type": "array", "items": { "type": "string" }, "description": "The ids of shapes and arrows. The arrows of a shape go with it." },
                    "direction": { "type": "string", "enum": ["down", "right"], "description": "Where the arrows lead. Down when you leave it out." },
                    "arrange": { "type": "boolean", "description": "Gives every shape a new place, also those that the user moved." },
                },
                "required": ["name"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": READ_DRAWING,
            "description": "Reads a drawing in words: its shapes with their ids, and what is connected. Without a name, it lists the drawings of the project.",
            "inputSchema": {
                "type": "object",
                "properties": { "name": text("The name of the drawing.") },
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": true },
        }),
        json!({
            "name": READ_NOTES,
            "description": "Reads the scratchpad of the user for this project, as Markdown.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
            "annotations": { "readOnlyHint": true },
        }),
        json!({
            "name": ADD_NOTES,
            "description": "Adds to the end of the scratchpad of the user. What stands there stays as it is. Only when the user wants it there.",
            "inputSchema": {
                "type": "object",
                "properties": { "text": text("Markdown, also with lists, to-dos (- [ ]) and tables.") },
                "required": ["text"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": SHOW,
            "description": "Opens one thing in the sidebar beside the chat, so that the user can look at it. Give exactly one of file, drawing, page and changes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "file": text("The path of a file from the project folder."),
                    "line": number("The line of the file, from 1."),
                    "drawing": text("The name of a drawing."),
                    "page": text("An address on this computer, such as http://localhost:3000."),
                    "changes": { "type": "boolean", "description": "What is not committed yet." },
                },
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": true },
        }),
        json!({
            "name": OPEN_TERMINAL,
            "description": "Opens a terminal beside the chat and writes a command in it. It does not run before the user presses Enter, \
                so tell the user what it does. Returns the id of the terminal.",
            "inputSchema": {
                "type": "object",
                "properties": { "command": text("One line.") },
                "required": ["command"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": READ_TERMINAL,
            "description": format!("Reads the last lines of a terminal that {OPEN_TERMINAL} opened."),
            "inputSchema": {
                "type": "object",
                "properties": { "terminal": number("The id of the terminal.") },
                "required": ["terminal"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": true },
        }),
    ]
}

pub fn call(team: &Team, tool: &str, arguments: &Value) -> Result<String, String> {
    if tool == OPEN_TERMINAL {
        check_command(text(arguments, "/command"))?;
    }
    let (id, answer) = team.open_call()?;
    team.tell(Event::AppCall { id: id.clone(), tool: tool.to_owned(), arguments: arguments.clone() });
    let result = answer.recv_timeout(PATIENCE);
    team.close_call(&id);
    match result {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => Err("The app did not answer in time.".to_owned()),
        Err(RecvTimeoutError::Disconnected) => Err("This chat was closed.".to_owned()),
    }
}

/// A line break or a key such as Escape would do something before the user has agreed.
pub(super) fn check_command(command: &str) -> Result<(), String> {
    if command.trim().is_empty() {
        return Err("There is no command.".to_owned());
    }
    if command.chars().any(char::is_control) {
        return Err("The command must be one line, without control characters. Join several with &&.".to_owned());
    }
    if command.len() > LONGEST_COMMAND {
        return Err("The command is too long. Write a script and name that.".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, OnceLock, Weak};

    use super::*;

    #[test]
    fn a_command_never_runs_by_itself() {
        for command in ["gh auth login", "cd app && pnpm dev", "echo “ü”"] {
            assert_eq!(check_command(command), Ok(()), "{command}");
        }
        for command in ["", " ", "rm a\n", "rm a\r", "ls\u{1b}[13~", "ls\u{3}", "ls\u{85}", &"a".repeat(LONGEST_COMMAND + 1)] {
            assert!(check_command(command).is_err(), "{command:?}");
        }
    }

    #[test]
    fn the_page_answers_a_call() {
        let page: Arc<OnceLock<Weak<Team>>> = Arc::default();
        let known = page.clone();
        let team = Team::new(std::env::temp_dir(), false, Vec::new(), PATIENCE, Box::new(move |event| {
            let Event::AppCall { id, tool, arguments } = event else { return };
            let team = known.get().and_then(Weak::upgrade).unwrap();
            let answer = if tool == DRAW { Ok(format!("Drew {}.", arguments["name"])) } else { Err("No.".to_owned()) };
            assert!(!team.answer_call("another", Ok(String::new())));
            assert!(team.answer_call(&id, answer));
        }));
        page.set(Arc::downgrade(&team)).unwrap();
        let wish = json!({ "name": "Plan" });
        assert!(call(&team, DRAW, &wish).unwrap_err().contains("over"), "nobody asked for it");
        team.begin_reply(&Prompt::default());
        assert_eq!(call(&team, DRAW, &wish).unwrap(), "Drew \"Plan\".");
        assert_eq!(call(&team, SHOW, &json!({ "changes": true })).unwrap_err(), "No.");
    }

    #[test]
    fn the_architecture_is_asked_for_and_taken_back() {
        let mut prompt = Prompt { text: "Build it".to_owned(), draws_first: true, ..Prompt::default() };
        assert!(add_drawing_note(&mut prompt) && prompt.text.contains("“Architecture”"));
        assert_eq!(super::super::past::spoken(&prompt.text), "Build it");
        let mut prompt = Prompt { text: "Go on".to_owned(), ..Prompt::default() };
        assert!(add_drawing_note(&mut prompt) && prompt.text.contains("turned off"));
        let mut command = Prompt { command: Some("compact".to_owned()), draws_first: true, ..Prompt::default() };
        assert!(!add_drawing_note(&mut command) && command.text.is_empty());
    }

    #[test]
    fn a_note_is_not_an_argument_of_a_command() {
        let mut prompt = Prompt { text: "Look".to_owned(), ..Prompt::default() };
        assert!(add_note(&mut prompt, false));
        assert!(prompt.text.contains(DRAW) && !prompt.text.contains("“browser”"));
        assert_eq!(super::super::past::spoken(&prompt.text), "Look");
        let mut command = Prompt { command: Some("compact".to_owned()), ..Prompt::default() };
        assert!(!add_note(&mut command, true) && command.text.is_empty());
    }
}
