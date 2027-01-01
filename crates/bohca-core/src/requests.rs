//! Keeps what BOHCA asked the internet for since it was started, so that anybody can look. It is
//! only in memory and never holds what was asked with an address, as keys are there.
use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
};

/// Enough for an evening. Covers alone can be thousands.
const KEPT: usize = 1_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    /// Unix seconds.
    pub at: i64,
    pub method: String,
    pub host: String,
    pub path: String,
}

/// All of those to one computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    pub name: String,
    pub count: usize,
    pub last: i64,
}

#[derive(Default)]
struct Log {
    /// The newest last.
    requests: VecDeque<Request>,
    hosts: Vec<Host>,
}

impl Log {
    fn note(&mut self, request: Request) {
        match self.hosts.iter_mut().find(|h| h.name == request.host) {
            Some(host) => {
                host.count += 1;
                host.last = request.at;
            }
            None => self.hosts.push(Host {
                name: request.host.clone(),
                count: 1,
                last: request.at,
            }),
        }
        if self.requests.len() == KEPT {
            self.requests.pop_front();
        }
        self.requests.push_back(request);
    }
}

static LOG: Mutex<Option<Log>> = Mutex::new(None);

/// `path` comes without the part behind the question mark.
pub fn note(method: &str, host: &str, path: &str) {
    let request = Request {
        at: crate::now(),
        method: method.to_owned(),
        host: host.to_owned(),
        path: path.split(['?', '#']).next().unwrap_or_default().to_owned(),
    };
    let mut log = LOG.lock().unwrap_or_else(PoisonError::into_inner);
    log.get_or_insert_default().note(request);
}

/// The computers that were asked, the last one first.
pub fn hosts() -> Vec<Host> {
    let log = LOG.lock().unwrap_or_else(PoisonError::into_inner);
    let mut hosts = (log.as_ref()).map_or_else(Vec::new, |log| log.hosts.clone());
    hosts.sort_by(|a, b| b.last.cmp(&a.last).then_with(|| a.name.cmp(&b.name)));
    hosts
}

/// The last requests to one computer, the newest first.
pub fn last_to(host: &str, most: usize) -> Vec<Request> {
    let log = LOG.lock().unwrap_or_else(PoisonError::into_inner);
    let requests = log.iter().flat_map(|log| log.requests.iter().rev());
    requests
        .filter(|request| request.host == host)
        .take(most)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_kept_without_what_was_asked() {
        note("GET", "one.test", "/a?key=secret");
        note("POST", "two.test", "/b");
        note("GET", "one.test", "/c#part");
        let hosts = hosts();
        let one = hosts.iter().find(|h| h.name == "one.test");
        assert_eq!(one.map(|h| h.count), Some(2));
        let paths: Vec<_> = (last_to("one.test", 5).into_iter())
            .map(|r| r.path)
            .collect();
        assert_eq!(paths, ["/c", "/a"]);
    }

    #[test]
    fn old_ones_make_room_but_stay_counted() {
        let mut log = Log::default();
        for at in 0..KEPT as i64 + 5 {
            log.note(Request {
                at,
                method: "GET".into(),
                host: "a.test".into(),
                path: "/".into(),
            });
        }
        assert_eq!(log.requests.len(), KEPT);
        assert_eq!(log.hosts[0].count, KEPT + 5);
    }
}
