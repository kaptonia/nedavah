//! What just changed, pushed to the pages that are looking at it.
//!
//! A page asks for the topics it shows; the answer is an event stream that stays open. Topics:
//! `work:<id>`, `author:<root>`, `talk:<slug>` for anyone, and the signed-in account's own
//! `me` topic for messages, notices and typing.
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

#[derive(Debug)]
pub struct Event {
    /// Counts up: a page that is told twice knows it.
    pub n: u64,
    pub topic: String,
    pub kind: &'static str,
    pub data: Value,
}

/// The last half minute is kept, so that what happened between a page reading its data and its
/// stream being open, or while a stream was being replaced, is told once the stream is there.
const KEEP: Duration = Duration::from_secs(30);
type Kept = Mutex<(u64, VecDeque<(Instant, Arc<Event>)>)>;

#[derive(Clone)]
pub struct Bus(broadcast::Sender<Arc<Event>>, Arc<Kept>);

impl Default for Bus {
    fn default() -> Bus { Bus(broadcast::channel(4096).0, Arc::default()) }
}

impl Bus {
    pub fn say(&self, topic: impl Into<String>, kind: &'static str, data: Value) {
        let Ok(mut k) = self.1.lock() else { return };
        k.0 += 1;
        let e = Arc::new(Event { n: k.0, topic: topic.into(), kind, data });
        while k.1.len() >= 4000 || k.1.front().is_some_and(|x| x.0.elapsed() > KEEP) { k.1.pop_front(); }
        k.1.push_back((Instant::now(), e.clone()));
        let _ = self.0.send(e);
    }
    pub fn me(&self, account: &str, kind: &'static str, data: Value) { self.say(format!("me:{account}"), kind, data) }
    /// What comes, after what came in the last `ago`. None when that reaches further back than is kept.
    pub fn listen(&self, ago: Duration) -> (broadcast::Receiver<Arc<Event>>, Option<Vec<Arc<Event>>>) {
        let rx = self.0.subscribe();
        let old = (ago <= KEEP).then(|| self.1.lock().map(|k| k.1.iter().filter(|x| x.0.elapsed() <= ago).map(|x| x.1.clone()).collect()).unwrap_or_default());
        (rx, old)
    }
}
