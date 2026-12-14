//! The service the app's views talk to: one per process, cheap to clone.

use std::collections::HashMap;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex, RwLock};

use gw2_api::{Authenticated, Gw2Client, StaticStore, Unauthenticated};
use gw2_db::Database;

use crate::Error;
use crate::dashboard::{self, AccountSummary, Dashboard};
use crate::key::{self, KeyCheck};

#[derive(Clone)]
pub struct Companion {
    inner: Arc<Inner>,
}

struct Inner {
    worker: Worker,
    db: Mutex<Database>,
    public: Gw2Client<Unauthenticated>,
    auth: RwLock<Option<Gw2Client<Authenticated>>>,
}

const API_KEY: &str = "api_key";

impl Companion {
    /// Open the database at `db_path` (created and migrated as needed) and restore the
    /// saved API key, if any.
    pub fn open(db_path: &Path) -> Result<Self, Error> {
        if let Some(dir) = db_path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::Database(e.to_string()))?;
        }
        let db = Database::open(db_path).map_err(|e| Error::Database(e.to_string()))?;
        Self::with_database(db)
    }

    /// The same over an in-memory database (tests).
    pub fn in_memory() -> Result<Self, Error> {
        Self::with_database(Database::in_memory().map_err(|e| Error::Database(e.to_string()))?)
    }

    fn with_database(db: Database) -> Result<Self, Error> {
        let worker = Worker::start()?;
        // Static data (items, currencies, …) persists in gw2-api's machine-wide store.
        let public = {
            let _guard = worker.handle.enter();
            Gw2Client::builder().store(StaticStore::global()).build()
        };
        let saved: Option<String> = db
            .conn()
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                [API_KEY],
                |row| row.get(0),
            )
            .ok();
        let auth = saved.and_then(|key| public.authenticate(key).ok());
        Ok(Self {
            inner: Arc::new(Inner {
                worker,
                db: Mutex::new(db),
                public,
                auth: RwLock::new(auth),
            }),
        })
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

    /// Check `key` against the API; if it works, save it and use it from now on.
    pub fn set_api_key(
        &self,
        key: String,
    ) -> impl Future<Output = Result<KeyCheck, Error>> + Send + 'static {
        let this = self.clone();
        self.run(move || async move {
            let key = key::normalise(&key).ok_or_else(|| Error::InvalidKey("that does not look like an API key".into()))?;
            let client = this.inner.public.authenticate(key.clone()).map_err(|e| Error::InvalidKey(e.to_string()))?;
            let check = check(&client).await?;
            {
                let db = this.inner.db.lock().map_err(|e| Error::Database(e.to_string()))?;
                db.conn()
                    .execute("INSERT OR REPLACE INTO settings (key, value) VALUES (?1, ?2)", [API_KEY, key.as_str()])
                    .map_err(|e| Error::Database(e.to_string()))?;
            }
            *this.inner.auth.write().map_err(|e| Error::Task(e.to_string()))? = Some(client);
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

    /// Wait for `future` from outside any runtime (tests).
    #[cfg(test)]
    fn block_on<T>(&self, future: impl Future<Output = T>) -> T {
        block_on_fresh(future)
    }
}

#[cfg(test)]
fn block_on_fresh<T>(future: impl Future<Output = T>) -> T {
    // A throwaway current-thread runtime: the result future is runtime-agnostic.
    tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a test runtime")
        .block_on(future)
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
    use super::*;

    #[test]
    fn without_a_key_the_dashboard_says_so() {
        let core = Companion::in_memory().unwrap();
        assert!(!core.has_key());
        let result = core.inner.worker.block_on(core.dashboard());
        assert!(matches!(result, Err(Error::NoKey)));
    }

    #[test]
    fn junk_is_rejected_before_any_request() {
        let core = Companion::in_memory().unwrap();
        let result = core.inner.worker.block_on(core.set_api_key("hello".into()));
        assert!(matches!(result, Err(Error::InvalidKey(_))));
        assert!(!core.has_key());
    }
}
