//! How many files the app can have open at once.

/// The most that macOS takes here, although it calls its own limit "unlimited".
#[cfg(unix)]
const WANTED: u64 = 10_240;

/// An app that Finder starts can open only 256 files. Each agent needs about ten, for its
/// pipes and its tools, and each terminal and call of Git needs some too.
#[cfg(unix)]
pub fn raise() {
    use rustix::process::{Resource, getrlimit, setrlimit};

    let mut limit = getrlimit(Resource::Nofile);
    let wanted = limit.maximum.map_or(WANTED, |most| most.min(WANTED));
    if limit.current.is_none_or(|now| now >= wanted) {
        return;
    }
    limit.current = Some(wanted);
    if let Err(error) = setrlimit(Resource::Nofile, limit) {
        eprintln!("Could not raise the limit of open files: {error}");
    }
}

#[cfg(not(unix))]
pub fn raise() {}

#[cfg(all(test, unix))]
mod tests {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

    #[test]
    fn raises_the_limit_of_an_app_from_finder() {
        let maximum = getrlimit(Resource::Nofile).maximum;
        setrlimit(Resource::Nofile, Rlimit { current: Some(256), maximum }).unwrap();
        super::raise();
        let now = getrlimit(Resource::Nofile).current;
        assert!(now.is_none_or(|now| now > 256), "{now:?}");
    }
}
