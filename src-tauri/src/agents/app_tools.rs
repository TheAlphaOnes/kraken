//! What an agent can do in the app itself: draw, take notes, show something to the user, prepare a command,
//! and use the iOS simulators and Android emulators. The page does the work, because the drawings, the sidebar, the terminals
//! and the simulators are there. Rust checks and waits. None of these tools asks the user, so none may run
//! or change anything outside `.kraken` on this computer, and the simulator tools only work in the simulator.
//! Those of `app_tasks.rs` run commands, and ask by themselves.

use std::{sync::mpsc::RecvTimeoutError, time::Duration};

use serde_json::{Value, json};

use super::{
    app_tasks,
    protocol::{AppReply, Event, Prompt, text},
    team::Team,
};

pub const DRAW: &str = "app_draw";
pub const READ_DRAWING: &str = "app_read_drawing";
pub const READ_CHAT: &str = "app_read_chat";
pub const READ_NOTES: &str = "app_read_notes";
pub const ADD_NOTES: &str = "app_add_notes";
pub const SHOW: &str = "app_show";
pub const OPEN_TERMINAL: &str = "app_open_terminal";
pub const READ_TERMINAL: &str = "app_read_terminal";
pub const SIMULATOR_LIST: &str = "app_simulator_list";
pub const SIMULATOR_OPEN: &str = "app_simulator_open";
pub const SIMULATOR_SCREENSHOT: &str = "app_simulator_screenshot";
pub const SIMULATOR_TAP: &str = "app_simulator_tap";
pub const SIMULATOR_SWIPE: &str = "app_simulator_swipe";
pub const SIMULATOR_TYPE: &str = "app_simulator_type";
pub const SIMULATOR_BUTTON: &str = "app_simulator_button";
pub const SIMULATOR_ROTATE: &str = "app_simulator_rotate";
pub const SIMULATOR_CLOSE: &str = "app_simulator_close";
pub const SIMULATOR_LAUNCH: &str = "app_simulator_launch";
pub const ALL: [&str; 18] = [
    DRAW,
    READ_DRAWING,
    READ_CHAT,
    READ_NOTES,
    ADD_NOTES,
    SHOW,
    OPEN_TERMINAL,
    READ_TERMINAL,
    SIMULATOR_LIST,
    SIMULATOR_OPEN,
    SIMULATOR_SCREENSHOT,
    SIMULATOR_TAP,
    SIMULATOR_SWIPE,
    SIMULATOR_TYPE,
    SIMULATOR_BUTTON,
    SIMULATOR_ROTATE,
    SIMULATOR_LAUNCH,
    SIMULATOR_CLOSE,
];

/// Shorter than any agent waits for a tool.
const PATIENCE: Duration = Duration::from_secs(30);
/// Starting an emulator can take four minutes, and its first picture more than one. A long text goes key by key.
const SIMULATOR_PATIENCE: Duration = Duration::from_secs(400);
const LONGEST_COMMAND: usize = 4000;
/// The keys that the simulator can press by name. Keep in step with `keys.ts`.
const KEYS: [&str; 8] = ["return", "delete", "tab", "escape", "up", "down", "left", "right"];
const MOST_TIMES: u64 = 50;

/// What the chat draws from the text of a reply (`render.ts`, `chart-data.ts`, `sealed-page.ts`). Keep them in step.
const RICH_REPLIES: &str = r#"This chat draws charts, diagrams and small interactive pages from code blocks in your reply. The user expects them without asking, so use them in the cases below. They are part of the reply and change no file, so they are also right when you may not edit. Put the block first, then only say what it does not show:
- You answer with three or more numbers to compare, or that change over time: draw them, in a code block of the language “chart” with JSON, such as {"type":"line","title":"Response time","unit":"ms","x":["Mon","Tue"],"series":[{"name":"p95","values":[120,98]}]}. The type is line, area, bar, or row for long names. At most 6 series, one value or null for each label in x. “stacked”:true is for bar and row. Only real numbers that you measured or read, never invented ones.
- You explain how parts, steps or states belong together: a code block of the language “mermaid”.
- You explain something that is easier to understand by trying or seeing it, such as a curve, an algorithm, a layout or a calculation, or the user asks for a mockup, a comparison of designs or a tool: make it, in a code block that begins with ```page title="Name", with HTML, inline style and script. It runs in a closed frame: no network, no files, no storage, no libraries, pictures only as data: or inline SVG. Our styles for text, buttons, fields and tables are there already. Use the CSS variables --text, --muted, --faint, --surface, --hover, --border, --accent, --on-accent, --accent-text, --good, --warn, --bad, --chart-1 to --chart-6 and --radius, and no fixed colors. No background, border or padding around the whole page, and no title in it. Its width is that of the reply, from 320 to 760 px, and its content gives the height, so never use vh or height: 100%. It must work with the keyboard. Code for the project goes into files, not here.
- Files as links or as `folder/file.ts:12`, and pull requests, issues, commits and runs on GitHub as links with their whole address: they open in the app and show their state.
Short answers, and reports about changes in the code, stay text. At most two such blocks in a reply."#;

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
    let rich = RICH_REPLIES;
    prompt.text.push_str(&format!(
        "\n\n<krakencode_note>\nThis note is from the app, not from the user. Do not mention it. \
         You work in KrakenCode, a desktop app with drawings, terminals, a browser, an editor, a scratchpad and a sidebar beside this chat. \
         The tools of the server “krakencode” use them. Prefer them when they fit:\n\
         - {DRAW} makes and changes the diagrams of the project, such as an architecture, a flow or a data model. \
         Its arrows are attached to the shapes. Never write .opendraw files by hand. {READ_DRAWING} reads one, also one that the user drew.\n\
         - {READ_NOTES} reads the scratchpad, where the user keeps notes and to-dos of the project. \
         {ADD_NOTES} adds to it, when the user wants something kept there.\n\
         - {READ_CHAT} reads earlier messages or searches inside another chat that the user tagged with @ in this chat.\n\
         - {SHOW} opens a file, a drawing, the changes or a page of localhost beside the chat, when the user should look at it.\n\
         - {OPEN_TERMINAL} writes a command in a terminal for the user, who runs it. Use it for what only the user can do, \
         such as a login or a password. {READ_TERMINAL} reads what it printed.\n\
         - {} runs a command for you in a terminal that the user sees. For what goes on for long or stays, such as a server, \
         a watcher or a long build, use it and not your own background commands: you are told when it ends. {} reads it, \
         {} stops it. Run short commands yourself.{browser}\n\
         {rich}\n\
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
             Draw what runs or keeps data, not each file: 5 to 15 shapes, each with its name and in at most 8 words what it does. \
             When it gets more, keep the main parts there, and give the details of one part a drawing of its own. \
             Put what belongs together into an area with a color of its own, draw only the arrows that matter, \
             and write on each in 1 to 3 words what goes along it. Keep the ids that are there.\n\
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

/// The user chose in the settings to let agents use the simulator, or turned it off. False as above.
pub fn add_simulator_note(prompt: &mut Prompt) -> bool {
    if prompt.command.is_some() {
        return false;
    }
    let note = if prompt.uses_simulator {
        format!(
            "The user lets agents use the simulator of this Mac. The iOS simulators and Android emulators live in the right \
             sidebar beside the chat, where the user can watch them. Use these tools when a task is about an app on an iPhone, \
             iPad or Android device; they work with an iOS simulator or Android emulator:\n\
             - {SIMULATOR_LIST} lists those of this Mac, with their platforms, names, ids, versions and whether each runs. \
             It also says what is missing when Xcode, the Android SDK, Node.js or the simulator helper is not installed.\n\
             - {SIMULATOR_OPEN} opens one beside the chat, starts it when it is off, and waits until it shows its screen. \
             Name it by its name or id, or leave it out for one that runs. It can take a few minutes when it starts.\n\
             - {SIMULATOR_SCREENSHOT} gives you a picture of its screen, with its size in pixels. Look at it before you act, \
             and again after the screen changes.\n\
             - {SIMULATOR_TAP} taps at x and y, in pixels of the last screenshot: x from the left, y from the top. \
             {SIMULATOR_SWIPE} drags from one place to another. {SIMULATOR_TYPE} types text into the field that has the focus; \
             tap the field first. It also presses a key, such as return or delete. \
             {SIMULATOR_LAUNCH} opens a URL or starts an app by its bundle id or Android package name. \
             {SIMULATOR_BUTTON} presses home, app_switcher, lock or, on Android, back. {SIMULATOR_ROTATE} turns the screen.\n\
             - {SIMULATOR_CLOSE} closes the screen beside the chat, and leaves the simulator on.\n\
             These tools work only in the simulator or emulator, and never change the files of this computer. If Xcode, the \
             Android SDK, Node.js or the simulator helper is missing, tell the user."
        )
    } else {
        "The user turned off agents using the simulator in the settings. Do not use the simulator tools.".to_owned()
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
            "text": text("The name, and on the next line what it does in at most 8 words."),
            "color": color,
            "area": text("The name of the part of the system that it belongs to, such as “Website”. The shapes of an area stand together in a frame with this name. An empty one takes it out."),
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
            "text": text("What goes along it, in 1 to 3 words."),
            "color": color,
            "dashed": { "type": "boolean" },
            "heads": { "type": "string", "enum": ["end", "both", "none"] },
        },
        "required": ["from", "to"],
        "additionalProperties": false,
    });
    let picture = json!({
        "type": "object",
        "properties": {},
        "additionalProperties": false,
    });
    vec![
        json!({
            "name": DRAW,
            "description": "Draws in a drawing of the project, and shows it to the user. Say which shapes there are and what is connected. \
                The app finds the places, leads the arrows around the shapes and attaches them. One drawing has at most 16 shapes, so that it can be read at one look. \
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
            "name": READ_CHAT,
            "description": "Reads earlier messages or searches inside another chat that the user tagged with @ in this chat. \
                Without before or search, it reads the end of that chat.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "chat": text("The id of the tagged chat."),
                    "before": { "type": "integer", "minimum": 1, "description": "Read messages before this message number, to go back in pages." },
                    "search": text("Find messages containing these words, with their numbers."),
                },
                "required": ["chat"],
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": true },
        }),
        json!({
            "name": READ_NOTES,
            "description": "Reads the scratchpad of the user for this project, as Markdown.",
            "inputSchema": picture.clone(),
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
        json!({
            "name": SIMULATOR_LIST,
            "description": "Lists each iOS simulator and Android emulator of this Mac: its platform, name, id, version and whether it runs. \
                Also says what is missing when Xcode, the Android SDK, Node.js or the simulator helper is not installed.",
            "inputSchema": picture.clone(),
            "annotations": { "readOnlyHint": true },
        }),
        json!({
            "name": SIMULATOR_OPEN,
            "description": "Opens an iOS simulator or Android emulator in the right sidebar beside the chat so that you and the user \
                can see it, and starts it when it is off. Returns the size of its screen in pixels. It can take a few minutes when it starts.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "device": text("The name or id of the iOS simulator or Android emulator, such as “iPhone 17”. Leave it out for one that is running, or the first."),
                },
                "additionalProperties": false,
            },
        }),
        json!({
            "name": SIMULATOR_SCREENSHOT,
            "description": "Takes a picture of the screen of the open iOS simulator or Android emulator, after it stands still, and returns it to you with its size in pixels. \
                Look at it before you tap and after the screen changes. Tap and swipe use its pixels.",
            "inputSchema": picture.clone(),
            "annotations": { "readOnlyHint": true },
        }),
        json!({
            "name": SIMULATOR_TAP,
            "description": "Taps the screen of the open iOS simulator or Android emulator at x and y, in pixels of the picture from app_simulator_screenshot: \
                x from the left, y from the top.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "x": number("From the left of the picture, in pixels."),
                    "y": number("From the top of the picture, in pixels."),
                },
                "required": ["x", "y"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": SIMULATOR_SWIPE,
            "description": "Drags across the screen of the open iOS simulator or Android emulator, from one place to another, in pixels of the picture from app_simulator_screenshot.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "fromX": number("From the left of the picture, in pixels."),
                    "fromY": number("From the top of the picture, in pixels."),
                    "toX": number("From the left of the picture, in pixels."),
                    "toY": number("From the top of the picture, in pixels."),
                    "ms": number("How long the drag takes, in milliseconds. 250 when left out."),
                },
                "required": ["fromX", "fromY", "toX", "toY"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": SIMULATOR_TYPE,
            "description": "Types text into the field of the open iOS simulator or Android emulator that has the focus, or presses a key. Give either text \
                or key. Tap the field first. Text takes letters, digits, punctuation, spaces and new lines; not emoji or other scripts. \
                It cannot tell whether the field took it, so check with app_simulator_screenshot.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": text("The text to type."),
                    "key": { "type": "string", "enum": KEYS, "description": "A key to press instead of text." },
                    "times": { "type": "integer", "minimum": 1, "maximum": MOST_TIMES, "description": "How often the key is pressed. 1 when left out." },
                },
                "additionalProperties": false,
            },
        }),
        json!({
            "name": SIMULATOR_BUTTON,
            "description": "Presses a button of the open iOS simulator or Android emulator.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "button": { "type": "string", "enum": ["home", "app_switcher", "lock", "back"], "description": "home is the Home button, app_switcher shows the open apps, lock locks the screen, and back is Android's Back button, which iOS does not have." },
                },
                "required": ["button"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": SIMULATOR_ROTATE,
            "description": "Turns the screen of the open iOS simulator or Android emulator. Leave out orientation to turn between portrait and landscape.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "orientation": { "type": "string", "enum": ["portrait", "landscape_left", "landscape_right", "portrait_upside_down"] },
                },
                "additionalProperties": false,
            },
        }),
        json!({
            "name": SIMULATOR_LAUNCH,
            "description": "Opens a URL or starts an app in the open iOS simulator or Android emulator. Give either url or bundleId.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "url": text("An http or https address, or a link with the scheme of an app, such as myapp://settings. Not file:."),
                    "bundleId": text("The bundle id of an installed iOS app, such as com.apple.Preferences, or the package name of an Android app, such as com.android.settings."),
                },
                "additionalProperties": false,
            },
        }),
        json!({
            "name": SIMULATOR_CLOSE,
            "description": "Closes the screen of the iOS simulator or Android emulator beside the chat. It stays on.",
            "inputSchema": picture,
        }),
    ]
}

pub fn call(team: &Team, tool: &str, arguments: &Value) -> Result<AppReply, String> {
    if tool == OPEN_TERMINAL {
        check_command(text(arguments, "/command"))?;
    }
    if tool == SIMULATOR_TYPE {
        check_typing(arguments)?;
    }
    if tool == READ_CHAT {
        check_read_chat(arguments)?;
    }
    let (id, answer) = team.open_call()?;
    team.tell(Event::AppCall { id: id.clone(), tool: tool.to_owned(), arguments: arguments.clone() });
    let patience = if [SIMULATOR_OPEN, SIMULATOR_TYPE].contains(&tool) { SIMULATOR_PATIENCE } else { PATIENCE };
    let result = answer.recv_timeout(patience);
    team.close_call(&id);
    match result {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => Err("The app did not answer in time.".to_owned()),
        Err(RecvTimeoutError::Disconnected) => Err("This chat was closed.".to_owned()),
    }
}

/// Either text, or a named key and how often.
fn check_typing(arguments: &Value) -> Result<(), String> {
    let has_text = !text(arguments, "/text").is_empty();
    let key = &arguments["key"];
    let times = &arguments["times"];
    if key.is_null() {
        return match (has_text, times.is_null()) {
            (true, true) => Ok(()),
            (true, false) => Err("times goes with key, not with text.".to_owned()),
            (false, _) => Err("Give the text to type, or a key.".to_owned()),
        };
    }
    if has_text {
        return Err("Give either text or key, not both.".to_owned());
    }
    if !key.as_str().is_some_and(|key| KEYS.contains(&key)) {
        return Err(format!("key must be one of {}.", KEYS.join(", ")));
    }
    if !times.is_null() && !times.as_u64().is_some_and(|times| (1..=MOST_TIMES).contains(&times)) {
        return Err(format!("times must be a whole number from 1 to {MOST_TIMES}."));
    }
    Ok(())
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

pub(super) fn check_read_chat(arguments: &Value) -> Result<(), String> {
    let chat = arguments.get("chat").and_then(Value::as_str).map(str::trim).unwrap_or("");
    if chat.is_empty() || chat.chars().any(char::is_control) {
        return Err("Give the id of the tagged chat.".to_owned());
    }
    if let Some(before) = arguments.get("before").filter(|value| !value.is_null())
        && !before.as_u64().is_some_and(|number| number >= 1)
    {
        return Err("before must be a positive message number.".to_owned());
    }
    if let Some(search) = arguments.get("search").filter(|value| !value.is_null()) {
        let Some(words) = search.as_str() else {
            return Err("search must be text.".to_owned());
        };
        if words.trim().is_empty() {
            return Err("Give the words to search for.".to_owned());
        }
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
    fn typing_takes_text_or_a_key() {
        for good in [json!({ "text": "a" }), json!({ "key": "return" }), json!({ "key": "delete", "times": 50 })] {
            assert_eq!(check_typing(&good), Ok(()), "{good}");
        }
        for bad in [
            json!({}),
            json!({ "text": "" }),
            json!({ "text": "a", "key": "tab" }),
            json!({ "text": "a", "times": 2 }),
            json!({ "key": "home" }),
            json!({ "key": 40 }),
            json!({ "key": "up", "times": 0 }),
            json!({ "key": "up", "times": 51 }),
            json!({ "key": "up", "times": 1.5 }),
            json!({ "key": "up", "times": "2" }),
        ] {
            assert!(check_typing(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_page_answers_a_call() {
        let page: Arc<OnceLock<Weak<Team>>> = Arc::default();
        let known = page.clone();
        let team = Team::new(std::env::temp_dir(), false, Vec::new(), PATIENCE, Box::new(move |event| {
            let Event::AppCall { id, tool, arguments } = event else { return };
            let team = known.get().and_then(Weak::upgrade).unwrap();
            let answer = if tool == DRAW { Ok(AppReply::text(format!("Drew {}.", arguments["name"]))) } else { Err("No.".to_owned()) };
            assert!(!team.answer_call("another", Ok(AppReply::default())));
            assert!(team.answer_call(&id, answer));
        }));
        page.set(Arc::downgrade(&team)).unwrap();
        let wish = json!({ "name": "Plan" });
        assert!(call(&team, DRAW, &wish).unwrap_err().contains("over"), "nobody asked for it");
        team.begin_reply(&Prompt::default());
        assert_eq!(call(&team, DRAW, &wish).unwrap().text, "Drew \"Plan\".");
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
    fn the_simulator_is_asked_for_and_taken_back() {
        let mut prompt = Prompt { text: "Open the app".to_owned(), uses_simulator: true, ..Prompt::default() };
        assert!(add_simulator_note(&mut prompt));
        assert!(prompt.text.contains(SIMULATOR_OPEN) && prompt.text.contains(SIMULATOR_SCREENSHOT));
        assert_eq!(super::super::past::spoken(&prompt.text), "Open the app");
        let mut prompt = Prompt { text: "Go on".to_owned(), ..Prompt::default() };
        assert!(add_simulator_note(&mut prompt) && prompt.text.contains("turned off"));
        let mut command = Prompt { command: Some("compact".to_owned()), uses_simulator: true, ..Prompt::default() };
        assert!(!add_simulator_note(&mut command) && command.text.is_empty());
    }

    #[test]
    fn a_note_is_not_an_argument_of_a_command() {
        let mut prompt = Prompt { text: "Look".to_owned(), ..Prompt::default() };
        assert!(add_note(&mut prompt, false));
        assert!(prompt.text.contains(DRAW) && prompt.text.contains(READ_CHAT) && !prompt.text.contains("“browser”"));
        assert_eq!(super::super::past::spoken(&prompt.text), "Look");
        let mut command = Prompt { command: Some("compact".to_owned()), ..Prompt::default() };
        assert!(!add_note(&mut command, true) && command.text.is_empty());
    }

    #[test]
    fn tool_list_matches_all_and_marks_read_chat_read_only() {
        let listed = list();
        let names: Vec<_> = listed.iter().map(|tool| tool["name"].as_str().unwrap()).collect();
        assert_eq!(names, ALL);
        let read_chat = listed.iter().find(|tool| tool["name"] == READ_CHAT).unwrap();
        assert_eq!(read_chat["annotations"]["readOnlyHint"], true);
        assert_eq!(read_chat["inputSchema"]["required"], json!(["chat"]));
    }

    #[test]
    fn read_chat_checks_its_arguments() {
        for valid in [
            json!({ "chat": "chat-1" }),
            json!({ "chat": "chat-1", "before": 5 }),
            json!({ "chat": "chat-1", "search": "login" }),
            json!({ "chat": "chat-1", "before": null, "search": null }),
        ] {
            assert_eq!(check_read_chat(&valid), Ok(()), "{valid}");
        }
        for invalid in [
            json!({}),
            json!({ "chat": "" }),
            json!({ "chat": "  " }),
            json!({ "chat": 123 }),
            json!({ "chat": "bad\nid" }),
            json!({ "chat": "chat-1", "before": 0 }),
            json!({ "chat": "chat-1", "before": -2 }),
            json!({ "chat": "chat-1", "before": 1.5 }),
            json!({ "chat": "chat-1", "before": "3" }),
            json!({ "chat": "chat-1", "search": "" }),
            json!({ "chat": "chat-1", "search": "   " }),
            json!({ "chat": "chat-1", "search": 42 }),
        ] {
            assert!(check_read_chat(&invalid).is_err(), "{invalid}");
        }
    }
}
