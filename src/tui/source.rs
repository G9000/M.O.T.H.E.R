//! Where the owner inbox reads and saves: the running Garden, or a database nobody else has open.
use crate::garden_open::{layout, running_garden};
use clap::Args;
use mother::{
    error::{Error, Result},
    garden::store::GardenStore,
};
use serde_json::{Value, json};
use std::path::PathBuf;

/// The request never reached the owner, so nothing about it is uncertain.
pub(super) const NOT_SENT: &str = "OWNER_STOPPED";

#[derive(Args, Debug)]
pub(crate) struct OpenInbox {
    /// Existing native database. Supply with --endpoint for a custom layout.
    #[arg(long, requires = "endpoint")]
    db: Option<PathBuf>,
    /// The owner's endpoint path for a custom layout.
    #[arg(long, requires = "db")]
    endpoint: Option<PathBuf>,
    /// Keep the window open after an error. The Windows tray uses this.
    #[arg(long, hide = true)]
    pub(super) hold: bool,
}

#[derive(Debug)]
pub(crate) enum Source {
    Direct(PathBuf),
    Live {
        database: PathBuf,
        endpoint: PathBuf,
        default_layout: bool,
    },
}

impl From<PathBuf> for Source {
    fn from(path: PathBuf) -> Self {
        Self::Direct(path)
    }
}

impl Source {
    /// Prefer the running Garden. Open the database directly only when its owner is stopped.
    pub(super) fn find(args: OpenInbox) -> Result<Self> {
        let default_layout = args.db.is_none();
        let (database, endpoint) = layout(args.db, args.endpoint)?;
        if endpoint.try_exists()? && running_garden(&database, &endpoint, default_layout)?.is_some()
        {
            return Ok(Self::Live {
                database,
                endpoint,
                default_layout,
            });
        }
        Ok(Self::Direct(database))
    }

    pub(super) fn live(&self) -> bool {
        matches!(self, Self::Live { .. })
    }

    pub(super) fn list(&self) -> Result<Value> {
        match self {
            Self::Direct(path) => GardenStore::open_active(path)?.v1_inbox_list(),
            Self::Live { .. } => self.ask(&json!({"action":"list"})),
        }
    }

    pub(super) fn get(&self, id: &str) -> Result<Value> {
        match self {
            Self::Direct(path) => GardenStore::open_active(path)?.v1_inbox_get(id),
            Self::Live { .. } => self.ask(&json!({"action":"get","id":id})),
        }
    }

    pub(super) fn review(&self, request: Value) -> Result<Value> {
        match self {
            Self::Direct(path) => GardenStore::open_active(path)?.v1_review_proposal(request),
            Self::Live { .. } => self.ask(&json!({"action":"review","request":request})),
        }
    }

    /// Look the owner up each time. Its port and key change whenever it restarts.
    fn ask(&self, request: &Value) -> Result<Value> {
        let Self::Live {
            database,
            endpoint,
            default_layout,
        } = self
        else {
            unreachable!("only a live source asks the owner")
        };
        let address = running_garden(database, endpoint, *default_layout)
            .and_then(|address| {
                address.ok_or_else(|| {
                    Error::domain(
                        NOT_SENT,
                        "M.O.T.H.E.R is not running. Start it from the tray, then try again.",
                    )
                })
            })
            .map_err(|error| Error::domain(NOT_SENT, error.into_message()))?;
        address.inbox(request)
    }
}
