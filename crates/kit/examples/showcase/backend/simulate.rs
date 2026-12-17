//! What can go wrong with the backend, on purpose: latency, failures, no connection,
//! missing permissions. The Simulate settings page (debug builds) and `--simulate`
//! switch these.

use std::collections::BTreeSet;
use std::fmt;
use std::time::Duration;

use veelume_kit::l10n::{Locale, Texts};

/// A part of the workshop's data, as permissions and failures are scoped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Area {
    Overview,
    Orders,
    Materials,
    Customers,
    Suppliers,
    Workshop,
}

impl Area {
    pub const ALL: [Area; 6] = [
        Area::Overview,
        Area::Orders,
        Area::Materials,
        Area::Customers,
        Area::Suppliers,
        Area::Workshop,
    ];

    /// The id `--simulate fail:<id>` takes.
    pub fn id(self) -> &'static str {
        match self {
            Area::Overview => "overview",
            Area::Orders => "orders",
            Area::Materials => "materials",
            Area::Customers => "customers",
            Area::Suppliers => "suppliers",
            Area::Workshop => "workshop",
        }
    }

    pub fn parse(id: &str) -> Option<Area> {
        Area::ALL.into_iter().find(|a| a.id() == id)
    }

    /// The area's name, as a label.
    pub fn label(self, t: Texts) -> String {
        match self {
            Area::Overview => tr!(t, "area-overview"),
            Area::Orders => tr!(t, "area-orders"),
            Area::Materials => tr!(t, "area-materials"),
            Area::Customers => tr!(t, "area-customers"),
            Area::Suppliers => tr!(t, "area-suppliers"),
            Area::Workshop => tr!(t, "area-workshop"),
        }
    }
}

/// How long the backend takes to answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Latency {
    /// At once (tests).
    None,
    /// 300 to 800 ms, like a server nearby.
    #[default]
    Normal,
    /// 3 s, like a poor connection.
    Slow,
}

impl Latency {
    pub const NORMAL_MS: std::ops::RangeInclusive<u64> = 300..=800;
    pub const SLOW: Duration = Duration::from_secs(3);
}

/// The switches. Read by every request when it is made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Simulate {
    pub latency: Latency,
    /// The next request fails, whatever its area; then this turns itself off.
    pub fail_next: bool,
    /// Every request for these areas fails.
    pub failing: BTreeSet<Area>,
    /// No request reaches the server.
    pub offline: bool,
    /// The user may not see these areas.
    pub denied: BTreeSet<Area>,
}

impl Simulate {
    /// Nothing simulated and no latency: what tests start from.
    #[cfg(test)]
    pub fn instant() -> Simulate {
        Simulate {
            latency: Latency::None,
            ..Simulate::default()
        }
    }

    /// Turn on the switches `--simulate` names, comma-separated: `instant`, `normal`,
    /// `slow`, `offline`, `fail-next`, `fail:<area>`, `deny:<area>` (areas: overview,
    /// orders, materials, customers, suppliers, workshop).
    pub fn apply(&mut self, switches: &str) -> Result<(), String> {
        for switch in switches.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            match switch.split_once(':') {
                Some(("fail", area)) => {
                    self.failing.insert(Self::area(area)?);
                }
                Some(("deny", area)) => {
                    self.denied.insert(Self::area(area)?);
                }
                Some(_) => return Err(format!("unknown switch {switch}")),
                None => match switch {
                    "instant" | "none" => self.latency = Latency::None,
                    "normal" => self.latency = Latency::Normal,
                    "slow" => self.latency = Latency::Slow,
                    "offline" => self.offline = true,
                    "fail-next" => self.fail_next = true,
                    _ => return Err(format!("unknown switch {switch}")),
                },
            }
        }
        Ok(())
    }

    fn area(id: &str) -> Result<Area, String> {
        Area::parse(id).ok_or_else(|| format!("unknown area {id}"))
    }

    /// Whether a request for `area` fails, and why; consumes `fail_next` when that is
    /// the reason.
    pub(super) fn outcome(&mut self, area: Area) -> Result<(), BackendError> {
        if self.offline {
            Err(BackendError::Offline)
        } else if self.denied.contains(&area) {
            Err(BackendError::Denied(area))
        } else if self.failing.contains(&area) {
            Err(BackendError::Unavailable(area))
        } else if self.fail_next {
            self.fail_next = false;
            Err(BackendError::Unavailable(area))
        } else {
            Ok(())
        }
    }
}

/// Why a request did not work, worded for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackendError {
    /// No connection at all.
    Offline,
    /// The server did not answer for this area.
    Unavailable(Area),
    /// The user may not see or change this area.
    Denied(Area),
    /// What was asked for is gone.
    NotFound(Gone),
    /// The undo window of a deleted order has passed.
    UndoExpired(u32),
    /// A value the backend refuses, with the reason.
    Invalid(Reason),
    /// The value of one field (its form id) the backend refuses, with the reason.
    Refused { field: &'static str, reason: Reason },
}

/// A record that no longer exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gone {
    Order(u32),
    Customer(u32),
    Product(u32),
    Material(u32),
    Supplier(u32),
}

/// Why the backend refuses a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    NoName,
    NoRate,
    PriceNotPositive,
    NoLines,
    DueNotAfterToday,
}

impl Reason {
    /// The reason as a sentence in `t`'s language.
    pub fn text(self, t: Texts) -> String {
        match self {
            Reason::NoName => tr!(t, "refused-no-name"),
            Reason::NoRate => tr!(t, "refused-no-rate"),
            Reason::PriceNotPositive => tr!(t, "refused-price"),
            Reason::NoLines => tr!(t, "refused-no-lines"),
            Reason::DueNotAfterToday => tr!(t, "refused-due"),
        }
    }
}

impl BackendError {
    /// Whether trying again could help (offline and server trouble), as opposed to
    /// errors only the user or an administrator can fix.
    #[cfg(test)]
    pub fn can_retry(&self) -> bool {
        matches!(self, BackendError::Offline | BackendError::Unavailable(_))
    }
}

impl BackendError {
    /// The error as the user reads it, in `t`'s language.
    pub fn message(&self, t: Texts) -> String {
        match self {
            BackendError::Offline => tr!(t, "error-offline"),
            BackendError::Unavailable(area) => tr!(t, "error-unavailable", area = area.id()),
            BackendError::Denied(area) => tr!(t, "error-denied", area = area.id()),
            BackendError::NotFound(gone) => {
                let (kind, id) = match *gone {
                    Gone::Order(n) => ("order", n),
                    Gone::Customer(n) => ("customer", n),
                    Gone::Product(n) => ("product", n),
                    Gone::Material(n) => ("material", n),
                    Gone::Supplier(n) => ("supplier", n),
                };
                tr!(t, "error-gone", kind = kind, id = id.to_string())
            }
            BackendError::UndoExpired(number) => {
                tr!(t, "error-undo-expired", number = number.to_string())
            }
            BackendError::Invalid(reason) | BackendError::Refused { reason, .. } => reason.text(t),
        }
    }
}

/// In English, for logs; views show [`BackendError::message`].
impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message(Texts::new(Locale::EN)))
    }
}

impl std::error::Error for BackendError {}
