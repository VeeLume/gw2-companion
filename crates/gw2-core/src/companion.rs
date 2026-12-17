//! The service the app's views talk to: one per process, cheap to clone.

use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex, RwLock};

use gw2_api::endpoints::items::ItemId;
use gw2_api::{Authenticated, Gw2Client, StaticStore, Unauthenticated};
use gw2_db::Database;
use gw2_db::models::{plans, settings};
use gw2_wiki_data::Dataset;
use tokio::sync::watch;

use crate::Error;
use crate::dashboard::{self, AccountSummary, Dashboard};
use crate::key::{self, KeyCheck};
use crate::plan::{self, Buying, Catalog, Change, Planned, SavedPlanState, SavedPlans, Tick, Way};

#[derive(Clone)]
pub struct Companion {
    inner: Arc<Inner>,
}

struct Inner {
    worker: Worker,
    db: Mutex<Database>,
    /// False for the in-memory database: nothing outlives the process.
    persistent: bool,
    public: Gw2Client<Unauthenticated>,
    auth: RwLock<Option<Gw2Client<Authenticated>>>,
    /// Bumped whenever the saved key changes, so views showing account data refresh.
    key_generation: watch::Sender<u64>,
    /// The wiki's data, once loaded.
    wiki: RwLock<Option<Arc<Dataset>>>,
    /// The planner's catalog, built on the first plan and again after new wiki data.
    catalog: Mutex<Option<Arc<Catalog>>>,
    /// What the account held at the last re-plan: the count a tick is checked against.
    held: Mutex<HashMap<ItemId, u64>>,
}

const API_KEY: &str = "api_key";

/// Tells a view that the saved API key changed (see [`Companion::key_changes`]).
pub struct KeyChanges(watch::Receiver<u64>);

impl KeyChanges {
    /// Resolves at the next change; `false` once the [`Companion`] is gone.
    pub async fn changed(&mut self) -> bool {
        self.0.changed().await.is_ok()
    }
}

impl Companion {
    /// Open the database at `db_path` (created and migrated as needed) and restore the
    /// saved API key, if any. Static data persists in gw2-api's machine-wide store.
    pub fn open(db_path: &Path) -> Result<Self, Error> {
        if let Some(dir) = db_path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let db = Database::open(db_path)?;
        Self::with_client(db, true, || {
            Gw2Client::builder().store(StaticStore::global()).build()
        })
    }

    /// Over an in-memory database: nothing is kept. For tests, and the app's fallback
    /// when its database cannot be opened ([`Companion::is_persistent`] tells).
    pub fn in_memory() -> Result<Self, Error> {
        Self::with_client(Database::in_memory()?, false, || {
            Gw2Client::builder().build()
        })
    }

    /// Over `db`, with the public client `client` builds (run inside the core's runtime;
    /// tests point it at a mock server). `persistent` says whether `db` outlives the run.
    pub fn with_client(
        db: Database,
        persistent: bool,
        client: impl FnOnce() -> Gw2Client<Unauthenticated>,
    ) -> Result<Self, Error> {
        let worker = Worker::start()?;
        let public = {
            let _guard = worker.handle.enter();
            client()
        };
        let auth = match settings::get(&db, API_KEY) {
            Ok(Some(key)) => public
                .authenticate(key)
                .inspect_err(|error| tracing::warn!(%error, "the saved API key is unusable"))
                .ok(),
            Ok(None) => None,
            Err(error) => {
                tracing::error!(%error, "could not read the saved API key");
                None
            }
        };
        Ok(Self {
            inner: Arc::new(Inner {
                worker,
                db: Mutex::new(db),
                persistent,
                public,
                auth: RwLock::new(auth),
                key_generation: watch::Sender::new(0),
                wiki: RwLock::new(None),
                catalog: Mutex::new(None),
                held: Mutex::new(HashMap::new()),
            }),
        })
    }

    /// Whether what this companion saves outlives the process.
    pub fn is_persistent(&self) -> bool {
        self.inner.persistent
    }

    /// Run the future `work` builds on the core's worker; the returned future can be
    /// awaited on any executor.
    fn run<T, W>(
        &self,
        work: impl FnOnce() -> W + Send + 'static,
    ) -> impl Future<Output = Result<T, Error>> + Send + 'static
    where
        T: Send + 'static,
        W: Future<Output = Result<T, Error>> + 'static,
    {
        self.inner.worker.run(work)
    }

    fn client(&self) -> Result<Gw2Client<Authenticated>, Error> {
        self.inner
            .auth
            .read()
            .map_err(|e| Error::Task(e.to_string()))?
            .clone()
            .ok_or(Error::NoKey)
    }

    /// Whether an API key is saved.
    pub fn has_key(&self) -> bool {
        self.inner.auth.read().map(|a| a.is_some()).unwrap_or(false)
    }

    /// A signal for every later change of the saved key.
    pub fn key_changes(&self) -> KeyChanges {
        KeyChanges(self.inner.key_generation.subscribe())
    }

    /// Check `key` against the API; if it works, save it and use it from now on.
    pub fn set_api_key(
        &self,
        key: String,
    ) -> impl Future<Output = Result<KeyCheck, Error>> + Send + 'static {
        let this = self.clone();
        self.run(move || async move {
            let key = key::normalise(&key)
                .ok_or_else(|| Error::InvalidKey("that does not look like an API key".into()))?;
            let client = this
                .inner
                .public
                .authenticate(key.clone())
                .map_err(|e| Error::InvalidKey(e.to_string()))?;
            let check = check(&client).await?;
            {
                let db = this.inner.db.lock().map_err(|e| Error::Task(e.to_string()))?;
                settings::set(&db, API_KEY, &key)?;
            }
            *this.inner.auth.write().map_err(|e| Error::Task(e.to_string()))? = Some(client);
            this.inner.key_generation.send_modify(|generation| *generation += 1);
            tracing::info!(account = %check.account, missing = check.missing.len(), "API key saved");
            Ok(check)
        })
    }

    /// Check the saved key against the API (the settings page's "Test connection").
    pub fn test_connection(
        &self,
    ) -> impl Future<Output = Result<KeyCheck, Error>> + Send + 'static {
        let client = self.client();
        self.run(move || async move { check(&client?).await })
    }

    /// Everything the dashboard shows, fetched fresh (the API caches account data
    /// for about five minutes on its side).
    pub fn dashboard(&self) -> impl Future<Output = Result<Dashboard, Error>> + Send + 'static {
        let client = self.client();
        let public = self.inner.public.clone();
        self.run(move || async move {
            let client = client?;
            // The endpoint values are borrowed by their request futures: bind them first.
            let (account, currencies, storage) =
                (client.account(), public.currencies(), public.materials());
            let (wallet, materials) = (account.wallet(), account.materials());
            let (account, wallet, materials, currencies, categories) = tokio::try_join!(
                account.get(),
                wallet.get(),
                materials.get(),
                currencies.all(),
                storage.all(),
            )?;
            // Owned ids only: no borrow of `materials` may live across the await below.
            let ids = dashboard::largest_ids(&materials);
            let names: HashMap<u32, String> = if ids.is_empty() {
                HashMap::new()
            } else {
                let items = public.items();
                items
                    .get_many(ids)
                    .await?
                    .into_iter()
                    .map(|item| (item.id.0, item.name))
                    .collect()
            };
            Ok(Dashboard {
                account: AccountSummary::from_account(&account),
                wallet: dashboard::wallet_lines(&wallet, &currencies),
                materials: dashboard::materials_summary(&materials, &categories, &names),
            })
        })
    }
}

impl Companion {
    /// Load the wiki's data from `path`. Until it is published and downloaded (decision
    /// 01a28068) it comes from `generate-wiki-data`'s output; without it, plans have no
    /// vendor offers.
    pub fn load_wiki_data(
        &self,
        path: PathBuf,
    ) -> impl Future<Output = Result<gw2_wiki_data::Source, Error>> + Send + 'static {
        let this = self.clone();
        self.run(move || async move {
            let dataset = Dataset::load(&path).map_err(|e| Error::WikiData(e.to_string()))?;
            let source = dataset.source.clone();
            *this
                .inner
                .wiki
                .write()
                .map_err(|e| Error::Task(e.to_string()))? = Some(Arc::new(dataset));
            *this
                .inner
                .catalog
                .lock()
                .map_err(|e| Error::Task(e.to_string()))? = None;
            tracing::info!(path = %path.display(), fetched = %source.fetched, "wiki data loaded");
            Ok(source)
        })
    }

    /// What it takes to make `count` of `item` from where the account stands (without a
    /// key, from nothing), not saved. The first plan fetches every recipe; gw2-api's store
    /// keeps them, so later plans read them from disk.
    pub fn plan(
        &self,
        item: ItemId,
        count: u64,
        buying: Buying,
    ) -> impl Future<Output = Result<Planned, Error>> + Send + 'static {
        let this = self.clone();
        self.run(move || async move {
            let auth = this.client().ok();
            let (catalog, wiki) = this.catalog().await?;
            plan::load::prepare(
                &this.inner.public,
                auth.as_ref(),
                &catalog,
                wiki,
                item,
                count,
                buying,
            )
            .await
        })
    }

    /// The planner's catalog, built on first use and again after new wiki data, and
    /// whether the wiki's offers are in it. Runs on the worker.
    async fn catalog(&self) -> Result<(Arc<Catalog>, bool), Error> {
        let wiki = self
            .inner
            .wiki
            .read()
            .map_err(|e| Error::Task(e.to_string()))?
            .clone();
        let cached = self
            .inner
            .catalog
            .lock()
            .map_err(|e| Error::Task(e.to_string()))?
            .clone();
        let catalog = match cached {
            Some(catalog) => catalog,
            None => {
                let built =
                    Arc::new(plan::load::catalog(&self.inner.public, wiki.as_deref()).await?);
                *self
                    .inner
                    .catalog
                    .lock()
                    .map_err(|e| Error::Task(e.to_string()))? = Some(built.clone());
                built
            }
        };
        Ok((catalog, wiki.is_some()))
    }

    fn db(&self) -> Result<std::sync::MutexGuard<'_, Database>, Error> {
        self.inner.db.lock().map_err(|e| Error::Task(e.to_string()))
    }

    /// Save a plan for `demands` after the others; returns its id. It is planned with the
    /// others by [`Companion::replan_saved`].
    pub fn save_plan(
        &self,
        demands: Vec<(ItemId, u64)>,
    ) -> impl Future<Output = Result<i64, Error>> + Send + 'static {
        let this = self.clone();
        self.run(move || async move {
            Ok(plans::add(
                &*this.db()?,
                &plan::demands_to_json(&demands),
                now(),
            )?)
        })
    }

    /// Forget a saved plan and its history.
    pub fn remove_saved_plan(
        &self,
        id: i64,
    ) -> impl Future<Output = Result<(), Error>> + Send + 'static {
        let this = self.clone();
        self.run(move || async move { Ok(plans::remove(&*this.db()?, id)?) })
    }

    /// Change what a saved plan makes or buys; what it remembers stays.
    pub fn set_saved_demands(
        &self,
        id: i64,
        demands: Vec<(ItemId, u64)>,
    ) -> impl Future<Output = Result<(), Error>> + Send + 'static {
        let this = self.clone();
        self.run(move || async move {
            Ok(plans::set_demands(
                &*this.db()?,
                id,
                &plan::demands_to_json(&demands),
            )?)
        })
    }

    /// Put the saved plans in this order: they share the account's stock in it.
    pub fn reorder_saved_plans(
        &self,
        ids: Vec<i64>,
    ) -> impl Future<Output = Result<(), Error>> + Send + 'static {
        let this = self.clone();
        self.run(move || async move { Ok(plans::reorder(&mut *this.db()?, &ids)?) })
    }

    /// Pin the way a saved plan gets `item` (never switched), or with `None` unpin it.
    pub fn pin(
        &self,
        id: i64,
        item: ItemId,
        way: Option<Way>,
    ) -> impl Future<Output = Result<(), Error>> + Send + 'static {
        self.edit_saved(id, move |state| match way {
            Some(way) => {
                state.pins.insert(item, way);
            }
            None => {
                state.pins.remove(&item);
            }
        })
    }

    /// Rule out a way for `item` in a saved plan, or allow it again.
    pub fn exclude(
        &self,
        id: i64,
        item: ItemId,
        way: Way,
        excluded: bool,
    ) -> impl Future<Output = Result<(), Error>> + Send + 'static {
        self.edit_saved(id, move |state| {
            if excluded {
                state.excluded.insert((item, way));
            } else {
                state.excluded.remove(&(item, way));
            }
        })
    }

    /// "I got `units` of `item` for this plan": counted until the API shows it.
    pub fn tick(
        &self,
        id: i64,
        item: ItemId,
        units: u64,
    ) -> impl Future<Output = Result<(), Error>> + Send + 'static {
        let seen = self
            .inner
            .held
            .lock()
            .map(|held| held.get(&item).copied().unwrap_or(0))
            .unwrap_or(0);
        self.edit_saved(id, move |state| {
            state.ticks.push(Tick {
                item,
                units,
                at: now(),
                seen,
            });
        })
    }

    fn edit_saved(
        &self,
        id: i64,
        edit: impl FnOnce(&mut SavedPlanState) + Send + 'static,
    ) -> impl Future<Output = Result<(), Error>> + Send + 'static {
        let this = self.clone();
        self.run(move || async move {
            let db = this.db()?;
            let row = plans::list(&db)?
                .into_iter()
                .find(|row| row.id == id)
                .ok_or_else(|| Error::SavedPlan(format!("there is no saved plan {id}")))?;
            let mut state = SavedPlanState::from_json(&row.state)
                .map_err(|e| Error::SavedPlan(format!("plan {id}: {e}")))?;
            edit(&mut state);
            Ok(plans::set_state(&db, id, &state.to_json())?)
        })
    }

    /// The switches a saved plan made, the latest first.
    pub fn saved_plan_history(
        &self,
        id: i64,
    ) -> impl Future<Output = Result<Vec<Change>, Error>> + Send + 'static {
        let this = self.clone();
        self.run(move || async move {
            plans::changes(&*this.db()?, id)?
                .into_iter()
                .map(|row| {
                    serde_json::from_str(&row.change)
                        .map_err(|e| Error::SavedPlan(format!("plan {id}: {e}")))
                })
                .collect()
        })
    }

    /// Plan every saved plan again from current prices and holdings, in the player's
    /// order, and save what they remember and the switches they made.
    pub fn replan_saved(
        &self,
        buying: Buying,
    ) -> impl Future<Output = Result<SavedPlans, Error>> + Send + 'static {
        let this = self.clone();
        self.run(move || async move {
            let saved = plan::load::saved_plans(&*this.db()?)?;
            let auth = this.client().ok();
            let (catalog, wiki) = this.catalog().await?;
            let (planned, done, held) = plan::load::replan_saved(
                &this.inner.public,
                auth.as_ref(),
                &catalog,
                wiki,
                saved,
                buying,
                now(),
            )
            .await?;
            plan::load::save_replanned(&*this.db()?, &done)?;
            *this
                .inner
                .held
                .lock()
                .map_err(|e| Error::Task(e.to_string()))? = held;
            Ok(planned)
        })
    }
}

/// Unix seconds.
fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

type Job = Box<dyn FnOnce() -> Pin<Box<dyn Future<Output = ()>>> + Send>;

/// One thread with a current-thread tokio runtime that runs every request.
///
/// gw2-api's futures are not `Send` for every lifetime (its paged `all()` goes through
/// a higher-ranked closure), so they cannot be spawned on a multi-thread runtime.
/// Built and run on this thread, they never need to be: only the job closure and the
/// result cross threads. One thread is plenty: the API's rate limit is the bottleneck.
struct Worker {
    jobs: tokio::sync::mpsc::UnboundedSender<Job>,
    handle: tokio::runtime::Handle,
}

impl Worker {
    fn start() -> Result<Self, Error> {
        let (jobs, mut incoming) = tokio::sync::mpsc::unbounded_channel::<Job>();
        let (ready, handle) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("gw2-core".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let _ = ready.send(Err(error.to_string()));
                        return;
                    }
                };
                let _ = ready.send(Ok(runtime.handle().clone()));
                let local = tokio::task::LocalSet::new();
                local.block_on(&runtime, async move {
                    while let Some(job) = incoming.recv().await {
                        tokio::task::spawn_local(job());
                    }
                });
            })
            .map_err(|e| Error::Task(e.to_string()))?;
        let handle = handle
            .recv()
            .map_err(|e| Error::Task(e.to_string()))?
            .map_err(Error::Task)?;
        Ok(Self { jobs, handle })
    }

    fn run<T, W>(
        &self,
        work: impl FnOnce() -> W + Send + 'static,
    ) -> impl Future<Output = Result<T, Error>> + Send + 'static
    where
        T: Send + 'static,
        W: Future<Output = Result<T, Error>> + 'static,
    {
        let (done, result) = tokio::sync::oneshot::channel();
        let job: Job = Box::new(move || {
            Box::pin(async move {
                let _ = done.send(work().await);
            })
        });
        let sent = self
            .jobs
            .send(job)
            .map_err(|_| Error::Task("the worker has stopped".into()));
        async move {
            sent?;
            result
                .await
                .map_err(|_| Error::Task("the request was dropped".into()))?
        }
    }
}

async fn check(client: &Gw2Client<Authenticated>) -> Result<KeyCheck, Error> {
    let (tokeninfo, account) = (client.tokeninfo(), client.account());
    let (token, account) = tokio::try_join!(tokeninfo.get(), account.get())
        .map_err(|e| Error::InvalidKey(e.to_string()))?;
    Ok(KeyCheck {
        account: account.name,
        key_name: token.name,
        missing: key::missing(&token.permissions),
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use wiremock::matchers::{header, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    const KEY: &str = "ABCDEF01-2345-6789-ABCD-EF0123456789ABCDEF01-2345-6789-ABCD-EF0123456789";

    /// A companion whose client talks to `server` only, with nothing shared.
    fn against(server: &MockServer, db: Database) -> Companion {
        let base = format!("{}/v2", server.uri());
        Companion::with_client(db, false, move || {
            Gw2Client::builder()
                .base_url(base)
                .cache_capacity(0)
                .rate_limit(1_000, 1_000)
                .max_retries(0)
                .build()
        })
        .unwrap()
    }

    async fn mock_account(server: &MockServer, status: u16) {
        let tokeninfo = serde_json::json!({
            "id": "ABCDEF01", "name": "companion", "type": "APIKey",
            "permissions": ["account", "wallet"]
        });
        let account = serde_json::json!({
            "id": "A1", "age": 3600, "name": "Tester.1234", "world": 2001,
            "created": "2015-01-01T00:00:00Z", "commander": false
        });
        let reply = |body: serde_json::Value| {
            if status == 200 {
                ResponseTemplate::new(200).set_body_json(body)
            } else {
                ResponseTemplate::new(status)
                    .set_body_json(serde_json::json!({"text": "Invalid access token"}))
            }
        };
        Mock::given(path("/v2/tokeninfo"))
            .and(header("authorization", format!("Bearer {KEY}").as_str()))
            .respond_with(reply(tokeninfo))
            .mount(server)
            .await;
        Mock::given(path("/v2/account"))
            .respond_with(reply(account))
            .mount(server)
            .await;
    }

    fn temp_db(name: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("gw2-core-{name}-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    #[tokio::test]
    async fn saved_plans_keep_what_the_player_sets() {
        let core = Companion::in_memory().unwrap();
        let twilight = core.save_plan(vec![(ItemId(30704), 1)]).await.unwrap();
        let sunrise = core.save_plan(vec![(ItemId(30703), 1)]).await.unwrap();
        core.pin(twilight, ItemId(19721), Some(Way::Buy))
            .await
            .unwrap();
        core.exclude(twilight, ItemId(19675), Way::Forge(3), true)
            .await
            .unwrap();
        core.tick(twilight, ItemId(19721), 250).await.unwrap();
        core.reorder_saved_plans(vec![sunrise, twilight])
            .await
            .unwrap();
        core.set_saved_demands(sunrise, vec![(ItemId(30703), 2)])
            .await
            .unwrap();

        let saved = plan::load::saved_plans(&core.db().unwrap()).unwrap();
        assert_eq!(
            saved.iter().map(|s| s.id).collect::<Vec<_>>(),
            [sunrise, twilight]
        );
        assert_eq!(saved[0].demands, [(ItemId(30703), 2)]);
        let state = &saved[1].state;
        assert_eq!(state.pins.get(&ItemId(19721)), Some(&Way::Buy));
        assert!(state.excluded.contains(&(ItemId(19675), Way::Forge(3))));
        assert_eq!((state.ticks[0].units, state.ticks[0].seen), (250, 0));
        core.pin(twilight, ItemId(19721), None).await.unwrap();
        assert!(core.saved_plan_history(twilight).await.unwrap().is_empty());

        core.remove_saved_plan(sunrise).await.unwrap();
        assert!(matches!(
            core.pin(sunrise, ItemId(1), None).await,
            Err(Error::SavedPlan(_))
        ));
    }

    #[tokio::test]
    async fn without_a_key_the_dashboard_says_so() {
        let core = Companion::in_memory().unwrap();
        assert!(!core.has_key());
        assert!(matches!(core.dashboard().await, Err(Error::NoKey)));
    }

    #[tokio::test]
    async fn junk_is_rejected_before_any_request() {
        let core = Companion::in_memory().unwrap();
        let result = core.set_api_key("hello".into()).await;
        assert!(matches!(result, Err(Error::InvalidKey(_))));
        assert!(!core.has_key());
    }

    #[tokio::test]
    async fn a_working_key_is_saved_used_and_announced() {
        let server = MockServer::start().await;
        mock_account(&server, 200).await;
        let core = against(&server, Database::in_memory().unwrap());
        let mut changes = core.key_changes();

        let check = core.set_api_key(format!("  {KEY}\n")).await.unwrap();
        assert_eq!(check.account, "Tester.1234");
        assert_eq!(check.key_name, "companion");
        assert_eq!(check.missing.len(), key::WANTED.len() - 2);
        assert!(core.has_key());
        let announced = tokio::time::timeout(Duration::from_secs(1), changes.changed()).await;
        assert_eq!(
            announced.ok(),
            Some(true),
            "views were not told about the new key"
        );
        let saved = settings::get(&core.inner.db.lock().unwrap(), API_KEY).unwrap();
        assert_eq!(saved.as_deref(), Some(KEY), "the key is saved trimmed");
    }

    #[tokio::test]
    async fn a_rejected_key_is_not_saved() {
        let server = MockServer::start().await;
        mock_account(&server, 401).await;
        let core = against(&server, Database::in_memory().unwrap());
        let result = core.set_api_key(KEY.into()).await;
        assert!(matches!(result, Err(Error::InvalidKey(_))), "{result:?}");
        assert!(!core.has_key());
        assert_eq!(
            settings::get(&core.inner.db.lock().unwrap(), API_KEY).unwrap(),
            None
        );
    }

    #[test]
    fn the_saved_key_is_restored_on_open() {
        let path = temp_db("restore");
        {
            let db = Database::open(&path).unwrap();
            settings::set(&db, API_KEY, KEY).unwrap();
        }
        let core = Companion::open(&path).unwrap();
        assert!(core.has_key());
        assert!(core.is_persistent());
        drop(core);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }
}
