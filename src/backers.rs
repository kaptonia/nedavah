//! Who stands behind an author or a project, and behind whom an account stands. Each person is one
//! line however often they paid: whether they subscribe, for how many months they have paid, and
//! how many times they gave once, and how much each time. Nobody is ordered by amounts, and no sums are
//! made of them.
use crate::accounts::card;
use crate::{company, identity, projects, works, App};
use rusqlite::params;
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub struct Line { pub id: i64, pub root: String, pub project: Option<String>, pub name: String, pub words: String, pub who: Option<String>, pub payer: String, pub time: i64, pub quiet: bool, pub plan: Option<String>, pub active: bool, pub began: i64, pub settled: bool, /// What was paid, or what is paid each month.
    pub value: String }
/// The account is the one that was signed in, or the payer's own when it has one here.
pub fn lines(app: &App, wh: &str, k: &str) -> Vec<Line> {
    app.db.run(|c| { let mut s = c.prepare(&format!("SELECT * FROM (SELECT s.id,s.root,s.project,s.name,s.words,coalesce(s.account,(SELECT address FROM accounts WHERE address=s.payer)) who,s.payer,s.time,s.seen<>'public',s.plan,coalesce(p.state='active',0),coalesce(p.began,0),s.state='settled',coalesce(p.amount,s.value) FROM supports s LEFT JOIN subs p ON p.id=s.plan WHERE s.state<>'hidden') WHERE {wh} ORDER BY id"))?;
        let r = s.query_map(params![k], |r| Ok(Line { id: r.get(0)?, root: r.get(1)?, project: r.get(2)?, name: r.get(3)?, words: r.get(4)?, who: r.get(5)?, payer: r.get(6)?, time: r.get(7)?, quiet: r.get(8)?, plan: r.get(9)?, active: r.get(10)?, began: r.get(11)?, settled: r.get(12)?, value: r.get(13)? }))?.collect(); r }).unwrap_or_default()
}
/// The months in which a subscription was in fact paid.
fn charged(app: &App, plan: &str) -> Vec<i64> { app.db.run(|c| { let mut s = c.prepare("SELECT month FROM charges WHERE sub=? ORDER BY month")?; let r = s.query_map([plan], |r| r.get(0))?.collect(); r }).unwrap_or_default() }

fn sum(app: &App, l: &[&Line]) -> Value {
    let m: BTreeSet<i64> = l.iter().filter_map(|x| x.plan.as_deref()).flat_map(|p| charged(app, p)).collect();
    json!({"since": l.iter().filter(|x| x.active).map(|x| x.began).min(), "was": l.iter().any(|x| x.plan.is_some()), "times": l.iter().filter(|x| x.plan.is_none()).count(), "last": l.iter().map(|x| x.time).max(), "quiet": l.iter().all(|x| x.quiet), "settled": l.iter().all(|x| x.settled),
        "months": m.len()})
}
/// Subscribers first, the longest standing at the head; then those who gave once, the latest at
/// the head. A name given to the author alone is shown to the author and to whoever gave it.
fn people(app: &App, l: Vec<Line>, own: bool, me: Option<&str>) -> Vec<Value> {
    let is_me = |x: &Line| me.is_some_and(|m| x.who.as_deref() == Some(m) || x.payer == m);
    let mut g: Vec<(String, Vec<&Line>)> = vec![];
    for x in l.iter().filter(|x| !x.quiet || own || is_me(x)) { let k = x.who.clone().unwrap_or_else(|| x.payer.clone()); match g.iter_mut().find(|y| y.0 == k) { Some(y) => y.1.push(x), None => g.push((k, vec![x])) } }
    let mut v: Vec<Value> = g.into_iter().map(|(_, l)| {
        let mut v = sum(app, &l);
        let z = l[l.len() - 1];
        if let Some(w) = &z.who { v["by"] = card(app, w) }
        v["name"] = json!(z.name);
        // What stands beside a subscription is said first; then the latest of what came with a payment.
        v["words"] = json!(l.iter().rev().find(|x| x.active && !x.words.is_empty()).or_else(|| l.iter().rev().find(|x| !x.words.is_empty())).map(|x| &x.words));
        // Each of them, the latest at the head: how much, and what was said then.
        v["each"] = json!(l.iter().rev().take(100).map(|x| json!({"at": if x.plan.is_some() { x.began } else { x.time }, "monthly": x.plan.is_some(), "value": x.value, "active": x.active, "words": x.words, "quiet": x.quiet, "id": (own || is_me(x)).then_some(x.id)})).collect::<Vec<_>>());
        v["mine"] = json!(l.iter().filter(|x| own || is_me(x)).map(|x| x.id).collect::<Vec<_>>());
        v
    }).collect();
    v.sort_by_key(|x| match x["since"].as_i64() { Some(t) => (0, t), None => (1, -x["last"].as_i64().unwrap_or(0)) });
    v.truncate(400);
    v
}
pub fn of_root(app: &App, root: &str, me: Option<&str>) -> Vec<Value> { people(app, lines(app, "root=?1 AND project IS NULL", root), me.is_some_and(|m| identity::root_of(app, m).as_deref() == Some(root) || company::is_member(app, root, m)), me) }
pub fn of_project(app: &App, p: &str, own: bool, me: Option<&str>) -> Vec<Value> { people(app, lines(app, "project=?1", p), own, me) }

/// Behind whom an account stands, one line for each author and each project. `all` is for the
/// account itself and holds what it told authors alone.
pub fn by_account(app: &App, a: &str, all: bool) -> Vec<Value> {
    if !all && !app.db.run(|c| c.query_row("SELECT supports_shown FROM accounts WHERE address=?", [a], |r| r.get::<_, bool>(0))).unwrap_or(false) { return vec![] }
    let l = lines(app, "who=?1", a);
    let mut g: Vec<((&str, Option<&str>), Vec<&Line>)> = vec![];
    for x in l.iter().filter(|x| all || !x.quiet) { let k = (x.root.as_str(), x.project.as_deref()); match g.iter_mut().find(|y| y.0 == k) { Some(y) => y.1.push(x), None => g.push((k, vec![x])) } }
    let mut v: Vec<Value> = g.into_iter().filter_map(|((root, p), l)| {
        let mut v = sum(app, &l);
        v["root"] = json!(root);
        v["author"] = works::face_of(app, root);
        v["name"] = v["author"]["name"].clone();
        if let Some(p) = p { v["project"] = projects::brief_of(app, p)? }
        Some(v)
    }).collect();
    v.sort_by_key(|x| match x["since"].as_i64() { Some(t) => (0, t), None => (1, -x["last"].as_i64().unwrap_or(0)) });
    v
}
