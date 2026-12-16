//! Workbench's domain: a small furniture workshop's materials, suppliers, customers,
//! products and orders. Plain data, no UI; money in whole cents, times in UTC.

mod seed;

#[cfg(test)]
pub use seed::{ARCHIVED, NEWCOMER};

use chrono::{DateTime, NaiveDate, Utc};
use veelume_kit::format::{Currency, Format, Formatted};
use veelume_kit::icons::Icon;
use veelume_kit::l10n::Texts;

pub type MaterialId = u32;
pub type SupplierId = u32;
pub type CustomerId = u32;
pub type ProductId = u32;
pub type OrderNumber = u32;

/// Money in whole cents of [`CURRENCY`].
pub type Cents = i64;

/// The workshop trades in euros.
pub const CURRENCY: Currency = Currency::EUR;

/// What a material is measured in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unit {
    Piece,
    Pack,
    Metre,
    SquareMetre,
    Litre,
    Kilogram,
}

impl Unit {
    /// `n` of this unit, as text in the format's language: 12 pieces, 84 m, 0 packs
    /// / 12 Stück, 84 m, 0 Packungen.
    pub fn quantity(self, f: &Format, n: u32) -> Formatted {
        match self {
            // A stock is a figure with its unit, "0 pieces" when none is left (not
            // "No pieces": the cell is a count).
            Unit::Piece => {
                let unit = if n == 1 {
                    tr!(f, "unit-piece")
                } else {
                    tr!(f, "unit-pieces")
                };
                f.amount(f64::from(n), 0, &unit)
            }
            Unit::Pack => {
                let unit = if n == 1 {
                    tr!(f, "unit-pack")
                } else {
                    tr!(f, "unit-packs")
                };
                f.amount(f64::from(n), 0, &unit)
            }
            Unit::Metre => f.amount(f64::from(n), 0, "m"),
            Unit::SquareMetre => f.amount(f64::from(n), 0, "m\u{b2}"),
            Unit::Litre => f.amount(f64::from(n), 0, "l"),
            Unit::Kilogram => f.amount(f64::from(n), 0, "kg"),
        }
    }
}

/// The six kinds of material the workshop stocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Timber,
    SheetGoods,
    Hardware,
    Fixings,
    Finishes,
    Upholstery,
}

impl Category {
    pub const ALL: [Category; 6] = [
        Category::Timber,
        Category::SheetGoods,
        Category::Hardware,
        Category::Fixings,
        Category::Finishes,
        Category::Upholstery,
    ];

    /// The category's name in `t`'s language.
    pub fn name(self, t: Texts) -> String {
        match self {
            Category::Timber => tr!(t, "category-timber"),
            Category::SheetGoods => tr!(t, "category-sheet-goods"),
            Category::Hardware => tr!(t, "category-hardware"),
            Category::Fixings => tr!(t, "category-fixings"),
            Category::Finishes => tr!(t, "category-finishes"),
            Category::Upholstery => tr!(t, "category-upholstery"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub id: MaterialId,
    pub name: String,
    pub category: Category,
    pub unit: Unit,
    pub stock: u32,
    /// Below this, the material should be ordered again.
    pub reorder_level: u32,
    pub unit_price: Cents,
    pub supplier: SupplierId,
    pub last_delivery: DateTime<Utc>,
    /// Stock at the end of each of the last weeks, oldest first, ending at `stock`:
    /// for a sparkline.
    pub history: Vec<u32>,
    /// A glyph to show where a material has no photo.
    pub icon: Option<Icon>,
    /// When its stock was last counted.
    pub counted: DateTime<Utc>,
}

impl Material {
    pub fn below_reorder(&self) -> bool {
        self.stock < self.reorder_level
    }

    /// What the stock is worth at the unit price.
    pub fn stock_value(&self) -> Cents {
        i64::from(self.stock) * self.unit_price
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Supplier {
    pub id: SupplierId,
    pub name: String,
    pub town: String,
    pub contact: String,
    pub email: String,
    /// Working days from order to delivery.
    pub lead_time_days: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Customer {
    pub id: CustomerId,
    pub name: String,
    pub town: String,
    /// A phone number or an email address.
    pub contact: String,
    pub notes: String,
    pub since: DateTime<Utc>,
}

/// One material a product uses, per unit made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Usage {
    pub material: MaterialId,
    pub quantity: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Product {
    pub id: ProductId,
    pub name: String,
    pub materials: Vec<Usage>,
    /// Workshop time per unit, in minutes.
    pub minutes: u32,
    /// The price the workshop set by hand; `None` follows the price its profile
    /// suggests ([`Data::list_price`]).
    pub price: Option<Cents>,
}

impl Product {
    /// What the materials of one unit cost.
    pub fn material_cost(&self, materials: &[Material]) -> Cents {
        self.materials
            .iter()
            .filter_map(|u| {
                materials
                    .iter()
                    .find(|m| m.id == u.material)
                    .map(|m| m.unit_price * i64::from(u.quantity))
            })
            .sum()
    }
}

/// Where an order is in the workshop.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OrderStatus {
    Draft,
    Confirmed,
    InProgress,
    Ready,
    Delivered,
}

impl OrderStatus {
    pub const ALL: [OrderStatus; 5] = [
        OrderStatus::Draft,
        OrderStatus::Confirmed,
        OrderStatus::InProgress,
        OrderStatus::Ready,
        OrderStatus::Delivered,
    ];

    /// The status as a label (its badge) in `t`'s language.
    pub fn label(self, t: Texts) -> String {
        match self {
            OrderStatus::Draft => tr!(t, "status-draft"),
            OrderStatus::Confirmed => tr!(t, "status-confirmed"),
            OrderStatus::InProgress => tr!(t, "status-in-progress"),
            OrderStatus::Ready => tr!(t, "status-ready"),
            OrderStatus::Delivered => tr!(t, "status-delivered"),
        }
    }

    /// The id a message selects on: `draft`, `in-progress`.
    pub fn id(self) -> &'static str {
        match self {
            OrderStatus::Draft => "draft",
            OrderStatus::Confirmed => "confirmed",
            OrderStatus::InProgress => "in-progress",
            OrderStatus::Ready => "ready",
            OrderStatus::Delivered => "delivered",
        }
    }

    /// Still to be made or handed over.
    pub fn is_open(self) -> bool {
        !matches!(self, OrderStatus::Ready | OrderStatus::Delivered)
    }

    /// The step after this one, if there is one.
    pub fn next(self) -> Option<OrderStatus> {
        match self {
            OrderStatus::Draft => Some(OrderStatus::Confirmed),
            OrderStatus::Confirmed => Some(OrderStatus::InProgress),
            OrderStatus::InProgress => Some(OrderStatus::Ready),
            OrderStatus::Ready => Some(OrderStatus::Delivered),
            OrderStatus::Delivered => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrderLine {
    pub product: ProductId,
    pub quantity: u32,
    /// The product's price when the order was taken.
    pub unit_price: Cents,
}

impl OrderLine {
    pub fn total(&self) -> Cents {
        self.unit_price * i64::from(self.quantity)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub number: OrderNumber,
    pub customer: CustomerId,
    pub lines: Vec<OrderLine>,
    pub status: OrderStatus,
    pub due: DateTime<Utc>,
    pub created: DateTime<Utc>,
    pub updated: DateTime<Utc>,
}

impl Order {
    /// The order's total: always the sum of its lines, never stored.
    pub fn total(&self) -> Cents {
        self.lines.iter().map(OrderLine::total).sum()
    }

    /// Late: past its due date and not yet delivered.
    pub fn is_late(&self, now: DateTime<Utc>) -> bool {
        self.status != OrderStatus::Delivered && self.due < now
    }
}

/// The workshop itself: who it is and how it prices its work.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkshopProfile {
    pub name: String,
    pub address: String,
    pub email: String,
    pub hourly_rate: Cents,
    /// The day the workshop opened.
    pub opened: NaiveDate,
    /// Where it is: a code of [`COUNTRIES`].
    pub country: String,
    /// What only the workshop sees.
    pub notes: String,
    /// Overhead on top of materials and labour, in percent.
    pub overhead_percent: u32,
    /// Margin on top of cost, in percent.
    pub margin_percent: u32,
}

impl WorkshopProfile {
    /// The price this profile suggests for something whose materials cost
    /// `material_cost` and that takes `minutes` of workshop time: materials and
    /// labour, plus overhead, plus margin, rounded up to whole euros.
    pub fn price_for(&self, material_cost: Cents, minutes: u32) -> Cents {
        let labour = self.hourly_rate * i64::from(minutes) / 60;
        let cost = material_cost + labour;
        let with_overhead = cost * (100 + i64::from(self.overhead_percent)) / 100;
        let price = with_overhead * (100 + i64::from(self.margin_percent)) / 100;
        (price + 99) / 100 * 100
    }
}

/// The countries a workshop can be in, by code.
pub const COUNTRIES: [&str; 6] = ["at", "be", "de", "gb", "ie", "nl"];

/// A country's name in `t`'s language.
pub fn country_name(code: &str, t: Texts) -> String {
    match code {
        "at" => tr!(t, "country-at"),
        "be" => tr!(t, "country-be"),
        "de" => tr!(t, "country-de"),
        "gb" => tr!(t, "country-gb"),
        "ie" => tr!(t, "country-ie"),
        "nl" => tr!(t, "country-nl"),
        other => other.to_uppercase(),
    }
}

/// What an activity entry is about, so a view can link to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    Order(OrderNumber),
    Material(MaterialId),
    Supplier(SupplierId),
    Workshop,
}

/// What happened, kept as data and said in the reader's language ([`Event::text`]).
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    OrderTaken {
        number: OrderNumber,
        customer: String,
    },
    OrderMoved {
        number: OrderNumber,
        status: OrderStatus,
    },
    OrderDeleted {
        number: OrderNumber,
    },
    OrderRestored {
        number: OrderNumber,
    },
    /// Delivered orders deleted for good.
    OrdersDeleted {
        count: usize,
    },
    Delivered {
        material: String,
    },
    StockCounted {
        material: String,
    },
    /// A stock count read from a file: how many materials it set.
    StockImported {
        count: usize,
    },
    SupplierRenamed {
        name: String,
    },
    /// A supplier changed what a material costs, by this many percent.
    PriceRaised {
        supplier: String,
        material: String,
        percent: u32,
    },
    ProductPriced {
        product: String,
    },
    ProfileSaved,
}

impl Event {
    /// The event as a sentence: "Order 1042 is now ready."
    pub fn text(&self, t: Texts) -> String {
        match self {
            Event::OrderTaken { number, customer } => {
                tr!(
                    t,
                    "event-order-taken",
                    number = number.to_string(),
                    customer = customer.as_str()
                )
            }
            Event::OrderMoved { number, status } => {
                tr!(
                    t,
                    "event-order-moved",
                    number = number.to_string(),
                    status = status.id()
                )
            }
            Event::OrderDeleted { number } => {
                tr!(t, "event-order-deleted", number = number.to_string())
            }
            Event::OrderRestored { number } => {
                tr!(t, "event-order-restored", number = number.to_string())
            }
            Event::OrdersDeleted { count } => tr!(t, "event-orders-deleted", count = *count),
            Event::Delivered { material } => {
                tr!(t, "event-delivered", material = material.as_str())
            }
            Event::StockCounted { material } => {
                tr!(t, "event-stock-counted", material = material.as_str())
            }
            Event::StockImported { count } => tr!(t, "event-stock-imported", count = *count),
            Event::SupplierRenamed { name } => {
                tr!(t, "event-supplier-renamed", name = name.as_str())
            }
            Event::PriceRaised {
                supplier,
                material,
                percent,
            } => tr!(
                t,
                "event-price-raised",
                supplier = supplier.as_str(),
                material = material.as_str(),
                percent = *percent
            ),
            Event::ProductPriced { product } => {
                tr!(t, "event-product-priced", product = product.as_str())
            }
            Event::ProfileSaved => tr!(t, "event-profile-saved"),
        }
    }
}

/// One line of the activity log, newest first in the store.
#[derive(Clone, Debug, PartialEq)]
pub struct Activity {
    pub at: DateTime<Utc>,
    pub subject: Subject,
    pub event: Event,
}

/// Everything the workshop knows, as the backend stores it.
#[derive(Clone, Debug, PartialEq)]
pub struct Data {
    pub materials: Vec<Material>,
    pub suppliers: Vec<Supplier>,
    pub customers: Vec<Customer>,
    pub products: Vec<Product>,
    pub orders: Vec<Order>,
    pub profile: WorkshopProfile,
    pub activity: Vec<Activity>,
}

impl Data {
    /// Believable data for a workshop at `now`, the same every time for the same `now`.
    pub fn seed(now: DateTime<Utc>) -> Data {
        seed::seed(now)
    }

    pub fn customer(&self, id: CustomerId) -> Option<&Customer> {
        self.customers.iter().find(|c| c.id == id)
    }

    pub fn product(&self, id: ProductId) -> Option<&Product> {
        self.products.iter().find(|p| p.id == id)
    }

    pub fn supplier(&self, id: SupplierId) -> Option<&Supplier> {
        self.suppliers.iter().find(|s| s.id == id)
    }

    #[cfg(test)]
    pub fn material(&self, id: MaterialId) -> Option<&Material> {
        self.materials.iter().find(|m| m.id == id)
    }

    /// What the product costs now: the price set by hand, else the suggested one.
    pub fn list_price(&self, product: &Product) -> Cents {
        product
            .price
            .unwrap_or_else(|| self.suggested_price(product))
    }

    /// The price the profile suggests for a product.
    pub fn suggested_price(&self, product: &Product) -> Cents {
        self.profile
            .price_for(product.material_cost(&self.materials), product.minutes)
    }

    pub fn order(&self, number: OrderNumber) -> Option<&Order> {
        self.orders.iter().find(|o| o.number == number)
    }

    /// The customer's name; empty when the customer is gone (a view says so).
    pub fn customer_name(&self, id: CustomerId) -> String {
        self.customer(id)
            .map_or_else(String::new, |c| c.name.clone())
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone as _;

    use super::*;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 16, 9, 30, 0).unwrap()
    }

    #[test]
    fn order_totals_are_the_sum_of_their_lines() {
        let data = Data::seed(now());
        for order in &data.orders {
            let sum: Cents = order
                .lines
                .iter()
                .map(|l| l.unit_price * i64::from(l.quantity))
                .sum();
            assert_eq!(order.total(), sum, "order {}", order.number);
            assert!(order.total() > 0, "order {} has a total", order.number);
        }
    }

    #[test]
    fn orders_are_whole() {
        let data = Data::seed(now());
        for order in &data.orders {
            assert!(!order.lines.is_empty(), "order {} has lines", order.number);
            assert!(data.customer(order.customer).is_some());
            assert!(
                order
                    .lines
                    .iter()
                    .all(|l| data.product(l.product).is_some())
            );
            assert!(order.lines.iter().all(|l| l.quantity > 0));
            assert!(order.created <= order.updated && order.updated <= now());
            assert!(order.due > order.created);
        }
    }

    #[test]
    fn references_resolve() {
        let data = Data::seed(now());
        for m in &data.materials {
            assert!(data.supplier(m.supplier).is_some(), "{}", m.name);
            assert_eq!(m.history.last(), Some(&m.stock), "{}", m.name);
            assert!(m.unit_price > 0);
        }
        for p in &data.products {
            assert!(!p.materials.is_empty());
            assert!(
                p.materials
                    .iter()
                    .all(|u| data.material(u.material).is_some())
            );
        }
    }

    #[test]
    fn suggested_prices_cover_cost() {
        let data = Data::seed(now());
        for p in &data.products {
            let cost = p.material_cost(&data.materials);
            let price = data.profile.price_for(cost, p.minutes);
            assert!(price > cost, "{}", p.name);
            assert_eq!(price % 100, 0, "whole euros");
        }
    }

    #[test]
    fn statuses_step_forward_to_delivered() {
        let mut status = OrderStatus::Draft;
        let mut steps = 0;
        while let Some(next) = status.next() {
            assert!(next > status);
            status = next;
            steps += 1;
        }
        assert_eq!((status, steps), (OrderStatus::Delivered, 4));
        assert!(OrderStatus::InProgress.is_open());
        assert!(!OrderStatus::Ready.is_open());
    }
}
