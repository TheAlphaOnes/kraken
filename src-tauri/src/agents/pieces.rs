//! An agent writes in pieces of a word or two. Each event makes the page run a script and draw again, so pieces that
//! come right after each other go there as one.

use std::{
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    thread,
    time::{Duration, Instant},
};

use super::protocol::Event;

/// Short enough that the words still flow.
const PAUSE: Duration = Duration::from_millis(50);

/// Passes events on in their order. Only words wait, and never the first ones after a pause.
pub fn gathered(send: impl Fn(Event) + Send + 'static) -> impl Fn(Event) + Send + Sync {
    let (sender, events) = channel();
    thread::spawn(move || pass_on(&events, send));
    move |event| {
        if sender.send(event).is_err() {
            eprintln!("could not report an agent event: nobody passes it on");
        }
    }
}

fn pass_on(events: &Receiver<Event>, send: impl Fn(Event)) {
    let mut waiting: Vec<Event> = Vec::new();
    let mut sent: Option<Instant> = None;
    loop {
        let next = if waiting.is_empty() {
            events.recv().map_err(|_| RecvTimeoutError::Disconnected)
        } else {
            let rest = sent.map_or(Duration::ZERO, |sent| PAUSE.saturating_sub(sent.elapsed()));
            events.recv_timeout(rest)
        };
        let is_over = matches!(next, Err(RecvTimeoutError::Disconnected));
        let goes_on = match next {
            Ok(event) => {
                let is_piece = words_of(&event).is_some();
                add(&mut waiting, event);
                is_piece && sent.is_some_and(|sent| sent.elapsed() < PAUSE)
            }
            Err(_) => false,
        };
        if goes_on {
            continue;
        }
        if !waiting.is_empty() {
            waiting.drain(..).for_each(&send);
            sent = Some(Instant::now());
        }
        if is_over {
            return;
        }
    }
}

/// Joins words with those before them of the same kind, from the same agent.
fn add(waiting: &mut Vec<Event>, mut event: Event) {
    if let Some((owner, is_thought, words)) = words_of_mut(&mut event) {
        let last = waiting.iter_mut().rev().filter_map(words_of_mut).find(|(other, ..)| *other == owner);
        if let Some((_, kind, text)) = last
            && kind == is_thought
        {
            text.push_str(words);
            return;
        }
    }
    waiting.push(event);
}

fn words_of(event: &Event) -> Option<&str> {
    match event {
        Event::Text { text } | Event::Thinking { text } => Some(text),
        Event::SubagentWork { work, .. } => words_of(work),
        _ => None,
    }
}

/// The subagent that they are from, whether they are a thought, and the words.
fn words_of_mut(event: &mut Event) -> Option<(Option<&str>, bool, &mut String)> {
    match event {
        Event::Text { text } => Some((None, false, text)),
        Event::Thinking { text } => Some((None, true, text)),
        Event::SubagentWork { id, work } => {
            let (_, is_thought, text) = words_of_mut(work)?;
            Some((Some(id), is_thought, text))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Event {
        Event::Text { text: text.to_owned() }
    }
    fn thought(text: &str) -> Event {
        Event::Thinking { text: text.to_owned() }
    }
    fn of(id: &str, work: Event) -> Event {
        Event::SubagentWork { id: id.to_owned(), work: Box::new(work) }
    }

    #[test]
    fn joins_only_words_that_follow_each_other() {
        let mut waiting = Vec::new();
        let events = [
            thought("a"), thought("b"), of("1", text("x")), of("2", text("y")), text("c"), of("1", text("z")),
            thought("d"), text("e"), of("1", thought("w")),
        ];
        events.into_iter().for_each(|event| add(&mut waiting, event));
        let expected = [
            thought("ab"), of("1", text("xz")), of("2", text("y")), text("c"), thought("d"), text("e"),
            of("1", thought("w")),
        ];
        assert_eq!(waiting, expected);
    }

    #[test]
    fn loses_nothing_and_keeps_the_order() {
        let (sender, events) = channel();
        let (out, got) = channel();
        sender.send(text("first ")).unwrap();
        (0..100).for_each(|i| sender.send(text(&format!("{i} "))).unwrap());
        sender.send(Event::Resting).unwrap();
        sender.send(text("last")).unwrap();
        sender.send(Event::Done).unwrap();
        drop(sender);
        pass_on(&events, |event| out.send(event).unwrap());
        drop(out);
        let got: Vec<_> = got.iter().collect();
        let many: String = (0..100).map(|i| format!("{i} ")).collect();
        assert_eq!(got, [text("first "), text(&many), Event::Resting, text("last"), Event::Done]);
    }

    #[test]
    fn words_do_not_wait_for_more() {
        let (out, got) = channel();
        let send = gathered(move |event| out.send(event).unwrap());
        send(text("one"));
        assert_eq!(got.recv_timeout(Duration::from_secs(2)).unwrap(), text("one"));
        send(text("two"));
        assert_eq!(got.recv_timeout(Duration::from_secs(2)).unwrap(), text("two"));
    }
}
