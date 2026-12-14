//! Recent host observations, limited to fixed messages and numeric request identifiers.
use std::{collections::VecDeque, sync::Mutex, time::SystemTime};

static EVENTS: Mutex<VecDeque<(SystemTime, String)>> = Mutex::new(VecDeque::new());
/// Store a bounded event about host state without request bodies, paths, PINs or keys.
pub fn record(message: &str, request: Option<u64>) {
    let mut events = EVENTS.lock().unwrap();
    if events.len() == 128 {
        events.pop_front();
    }
    let text = match request {
        Some(id) => format!("Request {id} · {message}"),
        None => message.into(),
    };
    events.push_back((SystemTime::now(), text));
}
/// Return recent events newest first, filtering by operator-supplied search text.
pub fn recent(filter: &str) -> Vec<(SystemTime, String)> {
    let filter = filter.to_lowercase();
    EVENTS
        .lock()
        .unwrap()
        .iter()
        .rev()
        .filter(|(_, message)| message.to_lowercase().contains(&filter))
        .cloned()
        .collect()
}
