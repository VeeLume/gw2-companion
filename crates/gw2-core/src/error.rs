/// What can go wrong, worded for the person reading it.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("No API key is saved yet.")]
    NoKey,
    #[error("The API key was rejected: {0}")]
    InvalidKey(String),
    #[error("The GW2 API failed: {0}")]
    Api(#[from] gw2_api::Gw2ApiError),
    #[error("The local database failed: {0}")]
    Database(#[from] gw2_db::DbError),
    #[error("A local file could not be written: {0}")]
    Io(#[from] std::io::Error),
    #[error("The wiki data could not be read: {0}")]
    WikiData(String),
    #[error("A saved plan could not be read: {0}")]
    SavedPlan(String),
    #[error("A background task failed: {0}")]
    Task(String),
}
