//! One SQLite file. Queries here are short, so one connection behind a lock is enough.
use anyhow::Result;
use rusqlite::Connection;
use std::path::Path;
use std::sync::Mutex;

pub struct Db(Mutex<Connection>);

/// The sample can turn its clock forward to show what a month brings.
pub static AHEAD: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);
fn ahead() -> i64 { AHEAD.load(std::sync::atomic::Ordering::Relaxed) }
pub fn now() -> i64 {
    ahead() + std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}
pub fn now_ms() -> i64 {
    ahead() * 1000 + std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        let c = Connection::open(path)?;
        c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=10000;")?;
        // Receipts once had no time to open and no mark of being paid, and the account on them.
        if c.prepare("SELECT 1 FROM pragma_table_info('receipts') WHERE name='account'")?.exists([])? { c.execute_batch("CREATE TABLE IF NOT EXISTS purchases(account TEXT NOT NULL, chain INTEGER NOT NULL, order_address TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(account,chain,order_address)); INSERT OR IGNORE INTO purchases SELECT account,chain,order_address,at FROM receipts WHERE account IS NOT NULL; DROP TABLE receipts;")?; }
        c.execute_batch(SCHEMA)?;
        // What the site already keeps is brought along: a column added since then.
        for (table, column, kind) in [("shops", "panel", "TEXT"), ("pictures", "let_go", "INTEGER"), ("arbiters", "alone", "INTEGER"), ("arbiters", "quotes", "TEXT"), ("meant", "root", "TEXT NOT NULL DEFAULT ''"), ("paid", "root", "TEXT NOT NULL DEFAULT ''"), ("paid", "told", "INTEGER NOT NULL DEFAULT 1")] {
            if !c.prepare(&format!("SELECT 1 FROM pragma_table_info('{table}') WHERE name='{column}'"))?.exists([])? { c.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}"))?; }
        }
        // A post once stood for one address; now for several.
        if c.prepare("SELECT 1 FROM pragma_table_info('posts') WHERE name='link'")?.exists([])? { c.execute_batch("BEGIN; ALTER TABLE posts ADD COLUMN links TEXT NOT NULL DEFAULT '[]'; UPDATE posts SET links=json_array(link) WHERE link IS NOT NULL; ALTER TABLE posts DROP COLUMN link; COMMIT;")?; }
        Ok(Db(Mutex::new(c)))
    }
    /// Runs `f` with the connection.
    pub fn run<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> rusqlite::Result<T> {
        let g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        f(&g)
    }
    /// Runs `f` in one transaction: all of it or none.
    pub fn tx<T, E: From<rusqlite::Error>>(&self, f: impl FnOnce(&Connection) -> Result<T, E>) -> Result<T, E> {
        let g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        g.execute_batch("BEGIN IMMEDIATE")?;
        match f(&g) {
            Ok(v) => { g.execute_batch("COMMIT")?; Ok(v) }
            Err(e) => { let _ = g.execute_batch("ROLLBACK"); Err(e) }
        }
    }
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS accounts(
  address TEXT PRIMARY KEY, kind TEXT NOT NULL, handle TEXT UNIQUE, handle_at INTEGER, name TEXT NOT NULL DEFAULT '',
  bio TEXT NOT NULL DEFAULT '', avatar TEXT, dm TEXT NOT NULL DEFAULT 'all', receipts INTEGER NOT NULL DEFAULT 1,
  supports_shown INTEGER NOT NULL DEFAULT 1, wears TEXT, home TEXT NOT NULL DEFAULT 'picks', suspended INTEGER NOT NULL DEFAULT 0, created_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS old_handles(handle TEXT PRIMARY KEY, address TEXT NOT NULL, until INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS nonces(nonce TEXT PRIMARY KEY, address TEXT NOT NULL, purpose TEXT NOT NULL, message TEXT NOT NULL, data TEXT, expires_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS sessions(token BLOB PRIMARY KEY, address TEXT NOT NULL, created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL);
-- The files are in `pictures/`, each under its digest.
CREATE TABLE IF NOT EXISTS pictures(sha TEXT PRIMARY KEY, w INTEGER, h INTEGER, by_account TEXT NOT NULL, at INTEGER NOT NULL, size INTEGER NOT NULL, let_go INTEGER);
-- Authors a reader wants to find again: seen by that reader alone, told to nobody, counted nowhere.
CREATE TABLE IF NOT EXISTS shelf(account TEXT NOT NULL, root TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(account,root));
-- What an author asks for a month. Without a price there is no subscribing.
CREATE TABLE IF NOT EXISTS prices(root TEXT PRIMARY KEY, amount TEXT NOT NULL, at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS saves(account TEXT NOT NULL, work TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(account,work));
-- What an author wrote beside a work, and who likes the work. A like taken back is held=0.
CREATE TABLE IF NOT EXISTS notes(work TEXT PRIMARY KEY, root TEXT NOT NULL, body TEXT NOT NULL, pics TEXT NOT NULL, at INTEGER NOT NULL, edited INTEGER, hidden TEXT);
CREATE INDEX IF NOT EXISTS notes_hidden ON notes(work) WHERE hidden IS NOT NULL;
CREATE TABLE IF NOT EXISTS likes(account TEXT NOT NULL, work TEXT NOT NULL, at INTEGER NOT NULL, held INTEGER NOT NULL, PRIMARY KEY(account,work));
CREATE INDEX IF NOT EXISTS likes_work ON likes(work, held);
CREATE INDEX IF NOT EXISTS saves_work ON saves(work);
CREATE TABLE IF NOT EXISTS blocks(account TEXT NOT NULL, other TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(account,other));
CREATE TABLE IF NOT EXISTS notices(id INTEGER PRIMARY KEY AUTOINCREMENT, account TEXT NOT NULL, kind TEXT NOT NULL, data TEXT NOT NULL, at INTEGER NOT NULL, read INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS notices_account ON notices(account, id);

-- Chain facts never change once settled, so each is asked for once.
CREATE TABLE IF NOT EXISTS anchors(chain INTEGER NOT NULL, tx TEXT NOT NULL, hash TEXT NOT NULL, block INTEGER NOT NULL, block_hash TEXT NOT NULL, time INTEGER NOT NULL, sender TEXT NOT NULL, verdict TEXT NOT NULL, entry BLOB, PRIMARY KEY(chain,tx,hash));
-- Zikaron identities read so far: the face table and what we take from it.
CREATE TABLE IF NOT EXISTS roots(root TEXT PRIMARY KEY, table_json TEXT, author_json TEXT, moment INTEGER, read_at INTEGER, error TEXT, seen_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS root_keys(key TEXT NOT NULL, root TEXT NOT NULL, PRIMARY KEY(key,root));
-- One platform account held against one identity.
CREATE TABLE IF NOT EXISTS bindings(
  root TEXT NOT NULL, platform TEXT NOT NULL, handle TEXT NOT NULL, state TEXT NOT NULL, stable_id TEXT, display TEXT, avatar TEXT,
  evidence TEXT, checked_at INTEGER, ok_at INTEGER, unread_at INTEGER, said_at INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(root,platform,handle));
CREATE INDEX IF NOT EXISTS bindings_account ON bindings(platform, handle);

CREATE TABLE IF NOT EXISTS works(
  id TEXT PRIMARY KEY, url TEXT NOT NULL UNIQUE, platform TEXT NOT NULL, kind TEXT NOT NULL, handle TEXT, stable_id TEXT, author_name TEXT,
  title TEXT NOT NULL, title_by TEXT NOT NULL DEFAULT 'platform', published_at INTEGER, precision TEXT NOT NULL DEFAULT 'none', thumb TEXT,
  repost INTEGER, source TEXT NOT NULL, topics TEXT NOT NULL DEFAULT '[]', added_by TEXT, added_at INTEGER NOT NULL, fetched_at INTEGER NOT NULL,
  gone_at INTEGER, hidden TEXT);
CREATE INDEX IF NOT EXISTS works_account ON works(platform, handle);
-- What an author published here: a work whose platform is `nedavah` and whose handle is the author's
-- identity. Its text and pictures are its note; `links` are outside addresses it stands for, `cards`
-- what the platforms say of the videos and the like it points to.
CREATE TABLE IF NOT EXISTS posts(work TEXT PRIMARY KEY, links TEXT NOT NULL DEFAULT '[]', cover TEXT, cards TEXT NOT NULL DEFAULT '{}');
-- "This came from that": said by whoever, shown side by side, judged by nobody.
CREATE TABLE IF NOT EXISTS links(kind TEXT NOT NULL, work TEXT NOT NULL, other TEXT NOT NULL, by_account TEXT NOT NULL, by_author INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL, PRIMARY KEY(kind,work,other));
-- An original that is not on this site: its address only.
CREATE TABLE IF NOT EXISTS outside(work TEXT NOT NULL, url TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(work,url));
CREATE INDEX IF NOT EXISTS links_other ON links(kind, other);
-- The Zikaron records of a work's source file, one entry of the author's ledger to each version,
-- and the authorization a derived work shows.
CREATE TABLE IF NOT EXISTS records(work TEXT NOT NULL, root TEXT NOT NULL, entry TEXT NOT NULL, seq INTEGER NOT NULL, content TEXT NOT NULL, label TEXT NOT NULL DEFAULT '', state TEXT NOT NULL, facts TEXT NOT NULL, time INTEGER, at INTEGER NOT NULL, checked_at INTEGER, PRIMARY KEY(work,entry));
CREATE TABLE IF NOT EXISTS grants(work TEXT PRIMARY KEY, badge TEXT NOT NULL, package BLOB, origin TEXT, facts TEXT NOT NULL, state TEXT NOT NULL, by_account TEXT NOT NULL, at INTEGER NOT NULL, checked_at INTEGER, read_at INTEGER, failed_at INTEGER);
CREATE TABLE IF NOT EXISTS grant_watch(entry TEXT NOT NULL, work TEXT NOT NULL, PRIMARY KEY(entry,work));

CREATE TABLE IF NOT EXISTS supports(
  id INTEGER PRIMARY KEY AUTOINCREMENT, root TEXT NOT NULL, work TEXT, chain INTEGER NOT NULL, tx TEXT NOT NULL, log_index INTEGER NOT NULL, block INTEGER NOT NULL,
  block_hash TEXT NOT NULL, time INTEGER NOT NULL, payer TEXT NOT NULL, to_address TEXT NOT NULL, value TEXT NOT NULL, account TEXT, name TEXT NOT NULL, words TEXT NOT NULL DEFAULT '',
  project TEXT, plan TEXT, seen TEXT NOT NULL DEFAULT 'public', state TEXT NOT NULL, at INTEGER NOT NULL, UNIQUE(chain,tx,log_index));
CREATE INDEX IF NOT EXISTS supports_root ON supports(root, id);
-- Monthly support: the plan on the chain, and what this site knows beside it. Months count from
-- year 0; `missed` is the month the author came and the wallet was short, `said_month` the one in
-- which the reader last wrote the words beside it.
CREATE TABLE IF NOT EXISTS subs(
  id TEXT PRIMARY KEY, chain INTEGER NOT NULL, root TEXT NOT NULL, payer TEXT NOT NULL, to_address TEXT NOT NULL, amount TEXT NOT NULL, account TEXT NOT NULL, work TEXT, project TEXT, company TEXT, name TEXT NOT NULL, words TEXT NOT NULL, seen TEXT NOT NULL DEFAULT 'public',
  state TEXT NOT NULL, reason TEXT, began INTEGER NOT NULL, months INTEGER NOT NULL, end_month INTEGER NOT NULL DEFAULT 0, last_month INTEGER NOT NULL DEFAULT 0, paid_at INTEGER NOT NULL DEFAULT 0, missed INTEGER NOT NULL DEFAULT 0, tx TEXT NOT NULL DEFAULT '', said_month INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS subs_root ON subs(root, state);
CREATE INDEX IF NOT EXISTS subs_company ON subs(company, state);
-- How far each contract has been read, and the reminders an author has had.
CREATE TABLE IF NOT EXISTS looked(name TEXT PRIMARY KEY, block INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS called(root TEXT NOT NULL, month INTEGER NOT NULL, step INTEGER NOT NULL, PRIMARY KEY(root,month,step));
CREATE INDEX IF NOT EXISTS subs_account ON subs(account);
-- The months a subscription was paid for, counted from year 0.
CREATE TABLE IF NOT EXISTS charges(sub TEXT NOT NULL, month INTEGER NOT NULL, tx TEXT NOT NULL, PRIMARY KEY(sub,month));
CREATE INDEX IF NOT EXISTS supports_project ON supports(project);
CREATE INDEX IF NOT EXISTS supports_account ON supports(account);
-- A project: some of an author's works under one purpose.
CREATE TABLE IF NOT EXISTS projects(id TEXT PRIMARY KEY, root TEXT NOT NULL, title TEXT NOT NULL, about TEXT NOT NULL, purpose TEXT NOT NULL, cover TEXT, works TEXT NOT NULL, price TEXT, open INTEGER NOT NULL, at INTEGER NOT NULL, hidden TEXT, company TEXT, stage TEXT NOT NULL DEFAULT 'on', version TEXT NOT NULL DEFAULT '');
CREATE INDEX IF NOT EXISTS projects_root ON projects(root);
CREATE INDEX IF NOT EXISTS projects_company ON projects(company);
-- Companies on the chain that a page or a project here belongs to. `none`: no page yet; `over`:
-- the company named a successor and can do nothing more. What stands is what its own proposals said.
CREATE TABLE IF NOT EXISTS companies(address TEXT PRIMARY KEY, ledger TEXT NOT NULL, name TEXT NOT NULL, about TEXT NOT NULL, price TEXT, version TEXT NOT NULL, state TEXT NOT NULL, hidden TEXT, at INTEGER NOT NULL, read_at INTEGER NOT NULL);
-- Who here is in a company: `who` is an author's identity or an account. `shown` is the one beside
-- the name; `listed` is their answer to being named on the company's page, null until they give one.
CREATE TABLE IF NOT EXISTS memberships(who TEXT NOT NULL, company TEXT NOT NULL, role TEXT NOT NULL, state TEXT NOT NULL, shown INTEGER NOT NULL, listed INTEGER, at INTEGER NOT NULL, checked_at INTEGER NOT NULL, PRIMARY KEY(who,company));
-- The company's own word: the addresses that hold a seat or manage it, as last read.
CREATE TABLE IF NOT EXISTS seats(company TEXT NOT NULL, address TEXT NOT NULL, role TEXT NOT NULL, PRIMARY KEY(company,address));
-- Wallets that have signed that they are an account's.
CREATE TABLE IF NOT EXISTS wallets(account TEXT NOT NULL, address TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(account,address));
CREATE INDEX IF NOT EXISTS wallets_address ON wallets(address);
CREATE INDEX IF NOT EXISTS memberships_company ON memberships(company);
-- Proposals written here for a company to pass, and what became of them.
CREATE TABLE IF NOT EXISTS acts(id TEXT PRIMARY KEY, company TEXT NOT NULL, kind TEXT NOT NULL, project TEXT, file_hash TEXT NOT NULL, files TEXT NOT NULL, calls TEXT NOT NULL, contents TEXT NOT NULL, from_id INTEGER NOT NULL, proposal INTEGER, state TEXT NOT NULL, why TEXT, deadline INTEGER NOT NULL, expiry INTEGER NOT NULL, by_account TEXT NOT NULL, at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS acts_project ON acts(project);
CREATE INDEX IF NOT EXISTS acts_state ON acts(state);
-- What a page said a coming payment is for, and the payments that were for a project.
CREATE TABLE IF NOT EXISTS meant(id TEXT PRIMARY KEY, project TEXT NOT NULL, chain INTEGER NOT NULL, to_address TEXT NOT NULL, value TEXT NOT NULL, payer TEXT, nots TEXT NOT NULL, next INTEGER NOT NULL, after INTEGER NOT NULL, until INTEGER NOT NULL, root TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS paid(chain INTEGER NOT NULL, tx TEXT NOT NULL, log_index INTEGER NOT NULL, project TEXT NOT NULL, payer TEXT NOT NULL, value TEXT NOT NULL, time INTEGER NOT NULL, root TEXT NOT NULL DEFAULT '', told INTEGER NOT NULL DEFAULT 1, PRIMARY KEY(chain,tx,log_index));
CREATE INDEX IF NOT EXISTS paid_project ON paid(project);
-- Badges an author made, and who was given which.
CREATE TABLE IF NOT EXISTS badges(id TEXT PRIMARY KEY, root TEXT NOT NULL, name TEXT NOT NULL, words TEXT NOT NULL, pic TEXT, glyph TEXT NOT NULL, tone INTEGER NOT NULL, at INTEGER NOT NULL, hidden TEXT);
CREATE INDEX IF NOT EXISTS badges_root ON badges(root);
CREATE TABLE IF NOT EXISTS given(badge TEXT NOT NULL, account TEXT NOT NULL, state TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(badge,account));
CREATE INDEX IF NOT EXISTS given_account ON given(account);
CREATE TABLE IF NOT EXISTS enough(root TEXT PRIMARY KEY, month TEXT NOT NULL, at INTEGER NOT NULL);

CREATE TABLE IF NOT EXISTS comments(id INTEGER PRIMARY KEY AUTOINCREMENT, work TEXT NOT NULL, account TEXT NOT NULL, body TEXT NOT NULL, reply_to INTEGER, at INTEGER NOT NULL, gone TEXT);
CREATE INDEX IF NOT EXISTS comments_work ON comments(work, id);

-- Messages. The server keeps public keys, wrapped keys and sealed bodies.
CREATE TABLE IF NOT EXISTS message_keys(address TEXT PRIMARY KEY, pub TEXT NOT NULL, made INTEGER NOT NULL, message TEXT NOT NULL, signature TEXT NOT NULL, mode TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS talks(id TEXT PRIMARY KEY, kind TEXT NOT NULL, pair TEXT UNIQUE, root TEXT, slug TEXT UNIQUE, meta TEXT NOT NULL DEFAULT '', meta_epoch INTEGER NOT NULL DEFAULT 0,
  join_rule TEXT NOT NULL DEFAULT 'invite', post_rule TEXT NOT NULL DEFAULT 'all', epoch INTEGER NOT NULL DEFAULT 0, stale INTEGER NOT NULL DEFAULT 0, seq INTEGER NOT NULL DEFAULT 0, last_at INTEGER NOT NULL, by_account TEXT NOT NULL, at INTEGER NOT NULL, gone INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS members(talk TEXT NOT NULL, account TEXT NOT NULL, role TEXT NOT NULL DEFAULT 'member', state TEXT NOT NULL, from_seq INTEGER NOT NULL DEFAULT 0, read_seq INTEGER NOT NULL DEFAULT 0,
  pinned INTEGER NOT NULL DEFAULT 0, muted INTEGER NOT NULL DEFAULT 0, silent_until INTEGER NOT NULL DEFAULT 0, cleared_seq INTEGER NOT NULL DEFAULT 0, hidden INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL, PRIMARY KEY(talk,account));
CREATE INDEX IF NOT EXISTS members_account ON members(account, state);
CREATE TABLE IF NOT EXISTS talk_keys(talk TEXT NOT NULL, epoch INTEGER NOT NULL, account TEXT NOT NULL, by_account TEXT NOT NULL, box TEXT NOT NULL, PRIMARY KEY(talk,epoch,account));
CREATE TABLE IF NOT EXISTS invites(id TEXT PRIMARY KEY, talk TEXT NOT NULL, by_account TEXT NOT NULL, boxes TEXT NOT NULL, hint TEXT NOT NULL, epoch INTEGER NOT NULL, approve INTEGER NOT NULL, expires_at INTEGER NOT NULL, max_uses INTEGER NOT NULL, uses INTEGER NOT NULL DEFAULT 0, gone INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS messages(talk TEXT NOT NULL, seq INTEGER NOT NULL, id TEXT NOT NULL, sender TEXT NOT NULL, epoch INTEGER NOT NULL, body TEXT NOT NULL, quiet INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL, gone INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(talk,seq), UNIQUE(talk,id));
CREATE TABLE IF NOT EXISTS files(id TEXT PRIMARY KEY, talk TEXT NOT NULL, by_account TEXT NOT NULL, size INTEGER NOT NULL, at INTEGER NOT NULL);

CREATE TABLE IF NOT EXISTS reports(id INTEGER PRIMARY KEY AUTOINCREMENT, by_account TEXT NOT NULL, kind TEXT NOT NULL, target TEXT NOT NULL, rule TEXT NOT NULL, note TEXT NOT NULL, proof TEXT NOT NULL, at INTEGER NOT NULL, state TEXT NOT NULL DEFAULT 'open', done_at INTEGER);

-- `guild` is what a shop had before `panel`, the judges and guilds of its choice, was kept.
CREATE TABLE IF NOT EXISTS shops(root TEXT PRIMARY KEY, open INTEGER NOT NULL, guild TEXT NOT NULL, panel TEXT, about TEXT NOT NULL DEFAULT '', market INTEGER NOT NULL DEFAULT 0, at INTEGER NOT NULL);
-- Items this site has taken off its shelves; they stay on the chain.
CREATE TABLE IF NOT EXISTS items_hidden(id TEXT PRIMARY KEY, rule TEXT NOT NULL);
-- What judges and guilds say of themselves on the registry, as last read.
CREATE TABLE IF NOT EXISTS arbiters(address TEXT NOT NULL, kind TEXT NOT NULL, name TEXT NOT NULL, at INTEGER NOT NULL, alone INTEGER, quotes TEXT, PRIMARY KEY(address,kind));
-- Quotes judges and guilds have published, by their hash: a listing names the one it was made under.
CREATE TABLE IF NOT EXISTS quotes(hash TEXT PRIMARY KEY, premium INTEGER NOT NULL, fee INTEGER NOT NULL, fixed TEXT NOT NULL, least TEXT NOT NULL, most TEXT NOT NULL, plain INTEGER NOT NULL);
-- What a creator fills in the same way item after item; `main` is the default one of its kind.
CREATE TABLE IF NOT EXISTS terms(id TEXT PRIMARY KEY, root TEXT NOT NULL, kind TEXT NOT NULL, name TEXT NOT NULL, body TEXT NOT NULL, main INTEGER NOT NULL, at INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS terms_root ON terms(root, kind);
CREATE TABLE IF NOT EXISTS shop_images(sha TEXT PRIMARY KEY, w INTEGER NOT NULL, h INTEGER NOT NULL);
-- Receipts of orders whose cases are not open (receipts.rs). `box` is sealed, `buyer` a keyed hash.
CREATE TABLE IF NOT EXISTS receipts(chain INTEGER NOT NULL, order_address TEXT NOT NULL, terms TEXT NOT NULL, seller TEXT NOT NULL, box BLOB NOT NULL, nonce BLOB NOT NULL, prev TEXT, buyer TEXT NOT NULL, amount TEXT NOT NULL, open_by INTEGER NOT NULL, at INTEGER NOT NULL, paid_at INTEGER, looked_at INTEGER NOT NULL, PRIMARY KEY(chain,order_address));
CREATE INDEX IF NOT EXISTS receipts_buyer ON receipts(buyer);
-- Orders an account handed the receipt of in: its purchases, on whatever device.
-- Who set out to pay in Eravon, by the word the way back carries.
CREATE TABLE IF NOT EXISTS buying(token TEXT PRIMARY KEY, account TEXT NOT NULL, at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS purchases(account TEXT NOT NULL, chain INTEGER NOT NULL, order_address TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(account,chain,order_address));
CREATE INDEX IF NOT EXISTS purchases_order ON purchases(order_address);
-- Whatever takes a picture off something marks it let go; one that nothing else shows is then gone
-- for everybody. One never yet shown is a draft's and has no mark.
CREATE TRIGGER IF NOT EXISTS face_off AFTER UPDATE OF avatar ON accounts WHEN OLD.avatar IS NOT NULL AND OLD.avatar IS NOT NEW.avatar BEGIN UPDATE pictures SET let_go=unixepoch() WHERE sha=OLD.avatar; END;
CREATE TRIGGER IF NOT EXISTS project_cover_off AFTER UPDATE OF cover ON projects WHEN OLD.cover IS NOT NULL AND OLD.cover IS NOT NEW.cover BEGIN UPDATE pictures SET let_go=unixepoch() WHERE sha=OLD.cover; END;
CREATE TRIGGER IF NOT EXISTS cover_off AFTER UPDATE OF cover ON posts WHEN OLD.cover IS NOT NULL AND OLD.cover IS NOT NEW.cover BEGIN UPDATE pictures SET let_go=unixepoch() WHERE sha=OLD.cover; END;
CREATE TRIGGER IF NOT EXISTS cover_gone AFTER DELETE ON posts WHEN OLD.cover IS NOT NULL BEGIN UPDATE pictures SET let_go=unixepoch() WHERE sha=OLD.cover; END;
CREATE TRIGGER IF NOT EXISTS badge_off AFTER UPDATE OF pic ON badges WHEN OLD.pic IS NOT NULL AND OLD.pic IS NOT NEW.pic BEGIN UPDATE pictures SET let_go=unixepoch() WHERE sha=OLD.pic; END;
CREATE TRIGGER IF NOT EXISTS badge_gone AFTER DELETE ON badges WHEN OLD.pic IS NOT NULL BEGIN UPDATE pictures SET let_go=unixepoch() WHERE sha=OLD.pic; END;
CREATE TRIGGER IF NOT EXISTS note_off AFTER UPDATE OF pics ON notes BEGIN UPDATE pictures SET let_go=unixepoch() WHERE sha IN (SELECT json_extract(value,'$.sha') FROM json_each(OLD.pics)); END;
CREATE TRIGGER IF NOT EXISTS note_gone AFTER DELETE ON notes BEGIN UPDATE pictures SET let_go=unixepoch() WHERE sha IN (SELECT json_extract(value,'$.sha') FROM json_each(OLD.pics)); END;
"#;

#[cfg(test)]
mod tests {
    use super::*;
    fn at(n: &str) -> std::path::PathBuf { std::env::temp_dir().join(format!("nedavah-db-{}-{n}", std::process::id())) }
    fn let_go(d: &Db, sha: &str) -> bool { d.run(|c| c.query_row("SELECT let_go IS NOT NULL FROM pictures WHERE sha=?", [sha], |r| r.get(0))).unwrap() }
    #[test]
    fn a_picture_is_let_go_by_whatever_wore_it() {
        let f = at("new"); let _ = std::fs::remove_file(&f);
        let d = Db::open(&f).unwrap();
        d.run(|c| c.execute_batch("INSERT INTO pictures(sha,by_account,at,size) VALUES('a','x',0,1),('b','x',0,1),('c','x',0,1); INSERT INTO posts(work,cover) VALUES('w','a'); INSERT INTO notes(work,root,body,pics,at) VALUES('w','r','','[{\"sha\":\"b\"}]',0);")).unwrap();
        assert!(!let_go(&d, "a") && !let_go(&d, "b"));
        d.run(|c| c.execute_batch("UPDATE posts SET links='[1]'; UPDATE posts SET cover='a'")).unwrap();
        assert!(!let_go(&d, "a"), "nothing changed");
        d.run(|c| c.execute_batch("DELETE FROM posts; DELETE FROM notes")).unwrap();
        assert!(let_go(&d, "a") && let_go(&d, "b") && !let_go(&d, "c"));
        let _ = std::fs::remove_file(&f);
    }
    /// What an earlier version left behind opens, gains what is new, and opens again.
    #[test]
    fn earlier_books_open() {
        let f = at("old"); let _ = std::fs::remove_file(&f);
        drop(Db::open(&f).unwrap());
        let c = Connection::open(&f).unwrap();
        for t in ["face_off", "project_cover_off", "cover_off", "cover_gone", "badge_off", "badge_gone", "note_off", "note_gone"] { c.execute_batch(&format!("DROP TRIGGER {t}")).unwrap(); }
        c.execute_batch("ALTER TABLE pictures DROP COLUMN let_go; DROP TABLE receipts; DROP TABLE purchases; CREATE TABLE receipts(chain INTEGER NOT NULL, order_address TEXT NOT NULL, terms TEXT NOT NULL, seller TEXT NOT NULL, box BLOB NOT NULL, nonce BLOB NOT NULL, account TEXT, prev TEXT, buyer TEXT, amount TEXT NOT NULL, at INTEGER NOT NULL, PRIMARY KEY(chain,order_address)); INSERT INTO receipts VALUES(1,'o','t','s',x'00',x'00','me',NULL,NULL,'1',5)").unwrap();
        drop(c);
        for _ in 0..2 { let d = Db::open(&f).unwrap(); assert_eq!(d.run(|c| c.query_row("SELECT account FROM purchases WHERE order_address='o'", [], |r| r.get::<_, String>(0))).unwrap(), "me"); d.run(|c| c.execute_batch("SELECT let_go FROM pictures; SELECT open_by FROM receipts")).unwrap(); }
        let _ = std::fs::remove_file(&f);
    }
}
