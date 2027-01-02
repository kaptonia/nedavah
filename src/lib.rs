//! Nedavah: whose work is this, and how to support them.
pub mod accounts;
pub mod arbiters;
pub mod backers;
pub mod badges;
pub mod carry;
pub mod bindings;
pub mod card;
pub mod chat;
pub mod client;
pub mod comments;
pub mod company;
pub mod members;
pub mod config;
pub mod db;
pub mod error;
pub mod fetch;
pub mod grants;
pub mod identity;
pub mod live;
pub mod moderation;
pub mod monthly;
pub mod notes;
pub mod pictures;
pub mod posts;
pub mod projects;
pub mod receipts;
pub mod rehearsal;
pub mod resolve;
pub mod shop;
pub mod terms;
pub mod support;
pub mod web;
pub mod works;

use anyhow::Result;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct ChainCtx {
    pub cfg: config::Chain,
    pub rpc: akhuzan_market::rpc::Rpc,
    pub logs: akhuzan_market::rpc::Rpc,
    pub times: Mutex<HashMap<u64, i64>>,
}

pub struct App {
    pub cfg: config::Config,
    pub db: db::Db,
    pub bus: live::Bus,
    pub resolver: resolve::Resolver,
    pub chains: Vec<ChainCtx>,
    pub gates: identity::Gates,
    pub grants_wake: tokio::sync::Notify,
    /// What the registries just wrote: entry ids, grant ids and keys, as log topics.
    pub grants_hits: Mutex<std::collections::HashSet<String>>,
    pub limits: web::Limits,
    pub shop: shop::Kernel,
    /// A rehearsal's made-up platform accounts.
    pub stage: Option<Arc<rehearsal::Stage>>,
}

impl App {
    pub fn new(cfg: config::Config) -> Result<Arc<App>> {
        db::AHEAD.store(cfg.ahead, std::sync::atomic::Ordering::Relaxed);
        std::fs::create_dir_all(cfg.data.join("files"))?;
        let http = akhuzan_market::rpc::http_client(Duration::from_secs(12))?;
        let stage = match &cfg.rehearsal { Some(_) => Some(Arc::new(rehearsal::Stage::open(cfg.data.join("platforms.json"))?)), None => None };
        let chains = cfg.chains.iter().map(|c| ChainCtx { cfg: c.clone(), rpc: akhuzan_market::rpc::Rpc::new(http.clone(), c.rpc.clone()), logs: akhuzan_market::rpc::Rpc::new(http.clone(), c.logs.clone()), times: Mutex::default() }).collect();
        let app = Arc::new(App {
            db: db::Db::open(&cfg.data.join("nedavah.db"))?,
            bus: live::Bus::default(),
            resolver: resolve::Resolver { net: Arc::new(fetch::Fetcher::new(cfg.stand_in.clone(), stage.clone(), cfg.host())?) },
            chains,
            gates: Default::default(),
            grants_wake: Default::default(),
            grants_hits: Default::default(),
            limits: Default::default(),
            shop: shop::Kernel::new(&cfg)?,
            stage,
            cfg,
        });
        pictures::move_out(&app)?;
        Ok(app)
    }
    pub fn chain(&self, id: u64) -> Option<&ChainCtx> { self.chains.iter().find(|c| c.cfg.id == id) }
    pub fn start(self: &Arc<App>) {
        for i in 0..self.chains.len() { tokio::spawn(identity::follow(self.clone(), i)); }
        tokio::spawn(bindings::daily(self.clone()));
        tokio::spawn(works::recheck(self.clone()));
        tokio::spawn(monthly::run(self.clone()));
        tokio::spawn(support::settle(self.clone()));
        tokio::spawn(projects::books(self.clone()));
        tokio::spawn(company::run(self.clone()));
        if self.cfg.companies { tokio::spawn(members::run(self.clone())); }
        tokio::spawn(grants::watch(self.clone()));
        tokio::spawn(shop::run(self.clone()));
        tokio::spawn(receipts::run(self.clone()));
        tokio::spawn(web::sweep(self.clone()));
    }
}
