//! The fake backend: the workshop's data in process, behind async functions that wait
//! and fail the way a server does (see [`Simulate`]).
//!
//! Views take the [`Backend`] global with [`backend`], call a function, and spawn the
//! future it returns with `cx.spawn`; every future is `'static` and runs on GPUI's
//! foreground executor. Waits use GPUI's timers, so tests run them on a fake clock.
//! After a write a view calls [`changed`], and every view observing [`Revision`]
//! reloads.

mod simulate;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::future::Future;
use std::rc::Rc;
use std::time::{Duration, Instant};

use chrono::{DateTime, Datelike as _, TimeZone as _, Utc};
pub use simulate::{Area, BackendError, Gone, Latency, Reason, Simulate};
use veelume_kit::gpui::{App, BackgroundExecutor, Global};

use crate::model::{
    Activity, Category, Cents, Customer, CustomerId, Data, Event, Material, MaterialId, Order,
    OrderLine, OrderNumber, OrderStatus, Product, ProductId, Subject, Supplier, SupplierId,
    WorkshopProfile,
};

pub type Result<T> = std::result::Result<T, BackendError>;

/// How long a deleted order can be restored.
pub const UNDO_WINDOW: Duration = Duration::from_secs(10);

/// How long the accounting system takes for one invoice.
pub const INVOICE_TIME: Duration = Duration::from_millis(150);

/// The workshop's server, in process. Cheap to clone: every clone is the same store.
#[derive(Clone)]
pub struct Backend {
    inner: Rc<RefCell<Inner>>,
    executor: BackgroundExecutor,
    /// The wall-clock time at `started`: the backend's "now" moves with the executor's
    /// clock, so tests see time pass only when they advance it.
    origin: DateTime<Utc>,
    started: Instant,
}

struct Inner {
    data: Data,
    simulate: Simulate,
    /// For latency: a sequence, not the system's randomness, so runs repeat.
    rng: u64,
    /// Deleted orders that can still be restored, with when that ends.
    deleted: Vec<(Order, Instant)>,
}

impl Global for Backend {}

/// Bumped after every change to the data or to [`Simulate`]: views observe it and
/// reload.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Revision(pub u64);

impl Global for Revision {}

/// The backend the app installed.
pub fn backend(cx: &App) -> Backend {
    cx.global::<Backend>().clone()
}

/// Tell every view that the data changed.
pub fn changed(cx: &mut App) {
    let next = cx.try_global::<Revision>().map_or(1, |r| r.0 + 1);
    cx.set_global(Revision(next));
}

/// The switches now in force.
pub fn simulate(cx: &App) -> Simulate {
    backend(cx).simulate()
}

/// Change the switches; views reload so the change shows at once.
pub fn set_simulate(cx: &mut App, update: impl FnOnce(&mut Simulate)) {
    let backend = backend(cx);
    let mut switches = backend.simulate();
    update(&mut switches);
    backend.set_simulate(switches);
    changed(cx);
}

/// The overview's numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct Overview {
    pub open: usize,
    /// Open orders at the end of each of the last eight weeks, oldest first, ending
    /// with now.
    pub open_by_week: Vec<usize>,
    /// What the stock was worth at the end of each of the last twelve weeks, oldest
    /// first: the week's last day and the value.
    pub stock_by_week: Vec<(DateTime<Utc>, Cents)>,
    pub ready: usize,
    pub late: usize,
    pub due_this_week: usize,
    pub revenue_this_month: Cents,
    /// Delivered revenue by month, oldest first: the month's first day and its total.
    pub revenue_by_month: Vec<(DateTime<Utc>, Cents)>,
    pub below_reorder: Vec<Material>,
    pub activity: Vec<Activity>,
}

/// Which orders a list shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OrderFilter {
    #[default]
    All,
    /// Draft, confirmed or in progress.
    Open,
    Ready,
    Delivered,
}

impl OrderFilter {
    pub fn admits(self, status: OrderStatus) -> bool {
        match self {
            OrderFilter::All => true,
            OrderFilter::Open => status.is_open(),
            OrderFilter::Ready => status == OrderStatus::Ready,
            OrderFilter::Delivered => status == OrderStatus::Delivered,
        }
    }
}

/// One order in a list.
#[derive(Clone, Debug, PartialEq)]
pub struct OrderRow {
    pub number: OrderNumber,
    pub customer: String,
    pub status: OrderStatus,
    pub due: DateTime<Utc>,
    pub total: Cents,
    pub updated: DateTime<Utc>,
    pub late: bool,
    /// Whole days past its due date, at least 1 while late; 0 when not late.
    pub days_late: i64,
    /// Days from now to its due date, in fractions; below zero once past.
    pub due_in_days: f64,
}

/// One line of an order, with its product's name (empty when the product is gone).
#[derive(Clone, Debug, PartialEq)]
pub struct LineRow {
    pub product: String,
    pub quantity: u32,
    pub unit_price: Cents,
    pub total: Cents,
}

/// An order with what it refers to.
#[derive(Clone, Debug, PartialEq)]
pub struct OrderDetail {
    pub order: Order,
    pub customer: Customer,
    pub lines: Vec<LineRow>,
}

/// A material with its supplier's name.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialRow {
    pub material: Material,
    pub supplier: String,
}

/// A customer with what they have ordered.
#[derive(Clone, Debug, PartialEq)]
pub struct CustomerRow {
    pub customer: Customer,
    pub orders: usize,
    pub spent: Cents,
    pub last_order: Option<DateTime<Utc>>,
}

/// What a customer has ordered: kept with the orders, so it loads with them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CustomerStats {
    pub orders: usize,
    /// Delivered value.
    pub spent: Cents,
    pub last_order: Option<DateTime<Utc>>,
}

/// A customer's record: who they are and their orders, newest first.
#[derive(Clone, Debug, PartialEq)]
pub struct CustomerRecord {
    pub row: CustomerRow,
    pub orders: Vec<OrderRow>,
}

/// What pricing needs: the profile, and each product with what its materials cost.
#[derive(Clone, Debug, PartialEq)]
pub struct Pricing {
    pub profile: WorkshopProfile,
    pub products: Vec<(Product, Cents)>,
}

/// A new order as the user entered it.
#[derive(Clone, Debug, PartialEq)]
pub struct NewOrder {
    pub customer: CustomerId,
    pub due: DateTime<Utc>,
    /// Product and quantity.
    pub lines: Vec<(ProductId, u32)>,
}

/// The records the app keeps at hand to find things at once (the command palette,
/// the new order's choices), as an app keeps a local index beside its server.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Index {
    /// Number, customer, status.
    pub orders: Vec<(OrderNumber, String, OrderStatus)>,
    /// Id, name, town.
    pub customers: Vec<(CustomerId, String, String)>,
    /// Id, name, town.
    pub suppliers: Vec<(SupplierId, String, String)>,
    /// Id, name, category.
    pub materials: Vec<(MaterialId, String, Category)>,
    /// Id, name, list price.
    pub products: Vec<(ProductId, String, Cents)>,
}

/// A supplier's price change ([`Backend::raise_a_price`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PriceRaise {
    pub supplier: SupplierId,
    pub supplier_name: String,
    pub material: String,
    pub percent: u32,
}

/// A deleted order, restorable until the undo window closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deleted {
    pub number: OrderNumber,
    pub undo_for: Duration,
}

/// "Now" for one request: the backend's wall clock and the executor's instant.
#[derive(Clone, Copy)]
struct Clock {
    utc: DateTime<Utc>,
    instant: Instant,
}

impl Backend {
    /// A backend over `data` whose clock reads `origin` now.
    pub fn new(
        data: Data,
        simulate: Simulate,
        origin: DateTime<Utc>,
        executor: BackgroundExecutor,
    ) -> Backend {
        Backend {
            inner: Rc::new(RefCell::new(Inner {
                data,
                simulate,
                rng: 0x00c0_ffee,
                deleted: Vec::new(),
            })),
            started: executor.now(),
            executor,
            origin,
        }
    }

    /// The seeded workshop at the current time, installed as the app's backend.
    pub fn install(simulate: Simulate, cx: &mut App) {
        let now = Utc::now();
        let backend = Backend::new(
            Data::seed(now),
            simulate,
            now,
            cx.background_executor().clone(),
        );
        cx.set_global(backend);
        cx.set_global(Revision::default());
    }

    pub fn simulate(&self) -> Simulate {
        self.inner.borrow().simulate.clone()
    }

    pub fn set_simulate(&self, simulate: Simulate) {
        self.inner.borrow_mut().simulate = simulate;
    }

    /// The backend's "now".
    pub fn now(&self) -> DateTime<Utc> {
        self.clock().utc
    }

    fn clock(&self) -> Clock {
        let instant = self.executor.now();
        let elapsed = instant.saturating_duration_since(self.started);
        Clock {
            utc: self.origin + chrono::Duration::from_std(elapsed).unwrap_or_default(),
            instant,
        }
    }

    /// One request: decided when made (latency, failure), answered after the wait.
    fn request<T, F>(
        &self,
        area: Area,
        answer: F,
    ) -> impl Future<Output = Result<T>> + 'static + use<T, F>
    where
        T: 'static,
        F: FnOnce(&mut Inner, Clock) -> Result<T> + 'static,
    {
        let this = self.clone();
        let (wait, outcome) = {
            let mut inner = this.inner.borrow_mut();
            let outcome = inner.simulate.outcome(area);
            // No connection fails at once; everything else waits for the "server".
            let wait = if outcome == Err(BackendError::Offline) {
                Duration::ZERO
            } else {
                inner.latency()
            };
            (wait, outcome)
        };
        async move {
            if !wait.is_zero() {
                this.executor.timer(wait).await;
            }
            outcome?;
            let clock = this.clock();
            let mut inner = this.inner.borrow_mut();
            inner.deleted.retain(|(_, until)| *until > clock.instant);
            answer(&mut inner, clock)
        }
    }

    pub fn overview(&self) -> impl Future<Output = Result<Overview>> + 'static + use<> {
        self.request(Area::Overview, |inner, clock| Ok(inner.overview(clock.utc)))
    }

    pub fn orders(
        &self,
        filter: OrderFilter,
    ) -> impl Future<Output = Result<Vec<OrderRow>>> + 'static + use<> {
        self.request(Area::Orders, move |inner, clock| {
            let data = &inner.data;
            let mut rows: Vec<OrderRow> = data
                .orders
                .iter()
                .filter(|o| filter.admits(o.status))
                .map(|o| order_row(data, o, clock.utc))
                .collect();
            rows.sort_by_key(|r| std::cmp::Reverse(r.number));
            Ok(rows)
        })
    }

    pub fn order(
        &self,
        number: OrderNumber,
    ) -> impl Future<Output = Result<OrderDetail>> + 'static + use<> {
        self.request(Area::Orders, move |inner, _| {
            let data = &inner.data;
            let order = data.order(number).ok_or_else(|| order_gone(number))?;
            let customer = data
                .customer(order.customer)
                .cloned()
                .ok_or(BackendError::NotFound(Gone::Customer(order.customer)))?;
            let lines = order
                .lines
                .iter()
                .map(|l| LineRow {
                    product: data
                        .product(l.product)
                        .map_or_else(String::new, |p| p.name.clone()),
                    quantity: l.quantity,
                    unit_price: l.unit_price,
                    total: l.total(),
                })
                .collect();
            Ok(OrderDetail {
                order: order.clone(),
                customer,
                lines,
            })
        })
    }

    pub fn materials(&self) -> impl Future<Output = Result<Vec<MaterialRow>>> + 'static + use<> {
        self.request(Area::Materials, |inner, _| {
            let data = &inner.data;
            Ok(data
                .materials
                .iter()
                .map(|m| MaterialRow {
                    material: m.clone(),
                    supplier: data
                        .supplier(m.supplier)
                        .map_or_else(String::new, |s| s.name.clone()),
                })
                .collect())
        })
    }

    /// Every customer, by name.
    pub fn customers(&self) -> impl Future<Output = Result<Vec<Customer>>> + 'static + use<> {
        self.request(Area::Customers, |inner, _| {
            let mut rows = inner.data.customers.clone();
            rows.sort_by(|a, b| a.name.cmp(&b.name));
            Ok(rows)
        })
    }

    /// What each customer has ordered: from the orders, so it fails with them.
    pub fn customer_stats(
        &self,
    ) -> impl Future<Output = Result<Vec<(CustomerId, CustomerStats)>>> + 'static + use<> {
        self.request(Area::Orders, |inner, _| {
            let data = &inner.data;
            Ok(data
                .customers
                .iter()
                .map(|c| (c.id, customer_stats(data, c.id)))
                .collect())
        })
    }

    pub fn customer(
        &self,
        id: CustomerId,
    ) -> impl Future<Output = Result<CustomerRecord>> + 'static + use<> {
        self.request(Area::Customers, move |inner, clock| {
            let data = &inner.data;
            let customer = data
                .customer(id)
                .ok_or(BackendError::NotFound(Gone::Customer(id)))?;
            let mut orders: Vec<OrderRow> = data
                .orders
                .iter()
                .filter(|o| o.customer == id)
                .map(|o| order_row(data, o, clock.utc))
                .collect();
            orders.sort_by_key(|o| std::cmp::Reverse(o.number));
            Ok(CustomerRecord {
                row: customer_row(data, customer),
                orders,
            })
        })
    }

    /// Every supplier, by name. What each supplies comes with the materials.
    pub fn suppliers(&self) -> impl Future<Output = Result<Vec<Supplier>>> + 'static + use<> {
        self.request(Area::Suppliers, |inner, _| {
            let mut rows = inner.data.suppliers.clone();
            rows.sort_by(|a, b| a.name.cmp(&b.name));
            Ok(rows)
        })
    }

    /// Orders past their due date and not yet delivered, the latest first.
    pub fn late_orders(&self) -> impl Future<Output = Result<Vec<OrderRow>>> + 'static + use<> {
        self.request(Area::Orders, |inner, clock| {
            let data = &inner.data;
            let mut rows: Vec<OrderRow> = data
                .orders
                .iter()
                .filter(|o| o.is_late(clock.utc))
                .map(|o| order_row(data, o, clock.utc))
                .collect();
            rows.sort_by_key(|r| std::cmp::Reverse(r.days_late));
            Ok(rows)
        })
    }

    /// Materials below their reorder level, the emptiest first.
    pub fn below_reorder(&self) -> impl Future<Output = Result<Vec<Material>>> + 'static + use<> {
        self.request(Area::Materials, |inner, _| Ok(below_reorder(&inner.data)))
    }

    pub fn profile(&self) -> impl Future<Output = Result<WorkshopProfile>> + 'static + use<> {
        self.request(Area::Workshop, |inner, _| Ok(inner.data.profile.clone()))
    }

    pub fn pricing(&self) -> impl Future<Output = Result<Pricing>> + 'static + use<> {
        self.request(Area::Workshop, |inner, _| {
            let data = &inner.data;
            Ok(Pricing {
                profile: data.profile.clone(),
                products: data
                    .products
                    .iter()
                    .map(|p| (p.clone(), p.material_cost(&data.materials)))
                    .collect(),
            })
        })
    }

    /// Set a material's stock after a count.
    pub fn set_stock(
        &self,
        id: MaterialId,
        stock: u32,
    ) -> impl Future<Output = Result<Material>> + 'static + use<> {
        self.request(Area::Materials, move |inner, clock| {
            let material = inner
                .data
                .materials
                .iter_mut()
                .find(|m| m.id == id)
                .ok_or(BackendError::NotFound(Gone::Material(id)))?;
            material.stock = stock;
            material.counted = clock.utc;
            if let Some(last) = material.history.last_mut() {
                *last = stock;
            }
            let material = material.clone();
            inner.log(
                clock.utc,
                Subject::Material(id),
                Event::StockCounted {
                    material: material.name.clone(),
                },
            );
            Ok(material)
        })
    }

    /// Rename a supplier.
    pub fn rename_supplier(
        &self,
        id: SupplierId,
        name: String,
    ) -> impl Future<Output = Result<Supplier>> + 'static + use<> {
        self.request(Area::Suppliers, move |inner, clock| {
            let name = name.trim().to_owned();
            if name.is_empty() {
                return Err(BackendError::Invalid(Reason::NoName));
            }
            let supplier = inner
                .data
                .suppliers
                .iter_mut()
                .find(|s| s.id == id)
                .ok_or(BackendError::NotFound(Gone::Supplier(id)))?;
            supplier.name = name.clone();
            let supplier = supplier.clone();
            inner.log(
                clock.utc,
                Subject::Supplier(id),
                Event::SupplierRenamed { name },
            );
            Ok(supplier)
        })
    }

    /// Set how many working days a supplier takes to deliver.
    pub fn set_lead_time(
        &self,
        id: SupplierId,
        days: u32,
    ) -> impl Future<Output = Result<Supplier>> + 'static + use<> {
        self.request(Area::Suppliers, move |inner, _| {
            let supplier = inner
                .data
                .suppliers
                .iter_mut()
                .find(|s| s.id == id)
                .ok_or(BackendError::NotFound(Gone::Supplier(id)))?;
            supplier.lead_time_days = days.max(1);
            Ok(supplier.clone())
        })
    }

    /// A supplier raises a material's price, as suppliers do on their own: the
    /// dearest material goes up by `percent`. What changed, for a notification.
    pub fn raise_a_price(&self, percent: u32) -> Option<PriceRaise> {
        let now = self.now();
        let mut inner = self.inner.borrow_mut();
        let data = &mut inner.data;
        let material = data.materials.iter_mut().max_by_key(|m| m.unit_price)?;
        material.unit_price = material.unit_price * i64::from(100 + percent) / 100;
        let (supplier_id, material_name) = (material.supplier, material.name.clone());
        let supplier = data.supplier(supplier_id)?.name.clone();
        let raise = PriceRaise {
            supplier: supplier_id,
            supplier_name: supplier.clone(),
            material: material_name.clone(),
            percent,
        };
        inner.log(
            now,
            Subject::Supplier(supplier_id),
            Event::PriceRaised {
                supplier,
                material: material_name,
                percent,
            },
        );
        Some(raise)
    }

    /// A stock count arrives from the scanner's file: every material counted now, at
    /// the stock it had. How many it set.
    pub fn import_stock_count(&self) -> usize {
        let now = self.now();
        let mut inner = self.inner.borrow_mut();
        let count = inner.data.materials.len();
        for material in &mut inner.data.materials {
            material.counted = now;
        }
        inner.log(now, Subject::Workshop, Event::StockImported { count });
        count
    }

    /// How many delivered orders the accounting system has yet to hear of.
    pub fn invoices_to_send(&self) -> usize {
        let inner = self.inner.borrow();
        inner
            .data
            .orders
            .iter()
            .filter(|o| o.status == OrderStatus::Delivered)
            .count()
            .min(40)
    }

    /// Send one invoice to the accounting system: a request like any other (it fails
    /// offline, with the orders failing, or with Fail the next request), taking
    /// [`INVOICE_TIME`].
    pub fn send_invoice(&self) -> impl Future<Output = Result<()>> + 'static + use<> {
        let this = self.clone();
        let outcome = self.inner.borrow_mut().simulate.outcome(Area::Orders);
        async move {
            this.executor.timer(INVOICE_TIME).await;
            outcome
        }
    }

    /// Move an order to `status`.
    pub fn set_status(
        &self,
        number: OrderNumber,
        status: OrderStatus,
    ) -> impl Future<Output = Result<Order>> + 'static + use<> {
        self.request(Area::Orders, move |inner, clock| {
            let order = inner
                .data
                .orders
                .iter_mut()
                .find(|o| o.number == number)
                .ok_or_else(|| order_gone(number))?;
            order.status = status;
            order.updated = clock.utc;
            let order = order.clone();
            inner.log(
                clock.utc,
                Subject::Order(number),
                Event::OrderMoved { number, status },
            );
            Ok(order)
        })
    }

    /// Delete an order; [`Backend::undo_delete`] restores it within [`UNDO_WINDOW`].
    pub fn delete_order(
        &self,
        number: OrderNumber,
    ) -> impl Future<Output = Result<Deleted>> + 'static + use<> {
        self.request(Area::Orders, move |inner, clock| {
            let at = inner
                .data
                .orders
                .iter()
                .position(|o| o.number == number)
                .ok_or_else(|| order_gone(number))?;
            let order = inner.data.orders.remove(at);
            inner.deleted.push((order, clock.instant + UNDO_WINDOW));
            inner.log(
                clock.utc,
                Subject::Order(number),
                Event::OrderDeleted { number },
            );
            Ok(Deleted {
                number,
                undo_for: UNDO_WINDOW,
            })
        })
    }

    /// Delivered orders whose last change is more than a year old, newest first.
    pub fn stale_delivered(
        &self,
    ) -> impl Future<Output = Result<Vec<OrderNumber>>> + 'static + use<> {
        self.request(Area::Orders, |inner, clock| {
            let year_ago = clock.utc - chrono::Duration::days(365);
            let mut numbers: Vec<OrderNumber> = inner
                .data
                .orders
                .iter()
                .filter(|o| o.status == OrderStatus::Delivered && o.updated < year_ago)
                .map(|o| o.number)
                .collect();
            numbers.reverse();
            Ok(numbers)
        })
    }

    /// Delete orders for good (no undo window): how many there were.
    pub fn delete_orders(
        &self,
        numbers: Vec<OrderNumber>,
    ) -> impl Future<Output = Result<usize>> + 'static + use<> {
        self.request(Area::Orders, move |inner, clock| {
            let before = inner.data.orders.len();
            inner.data.orders.retain(|o| !numbers.contains(&o.number));
            let gone = before - inner.data.orders.len();
            if gone > 0 {
                inner.log(
                    clock.utc,
                    Subject::Workshop,
                    Event::OrdersDeleted { count: gone },
                );
            }
            Ok(gone)
        })
    }

    /// Restore an order deleted less than [`UNDO_WINDOW`] ago.
    pub fn undo_delete(
        &self,
        number: OrderNumber,
    ) -> impl Future<Output = Result<Order>> + 'static + use<> {
        self.request(Area::Orders, move |inner, clock| {
            let at = inner
                .deleted
                .iter()
                .position(|(o, _)| o.number == number)
                .ok_or(BackendError::UndoExpired(number))?;
            let (order, _) = inner.deleted.remove(at);
            let at = inner
                .data
                .orders
                .partition_point(|o| o.number < order.number);
            inner.data.orders.insert(at, order.clone());
            inner.log(
                clock.utc,
                Subject::Order(number),
                Event::OrderRestored { number },
            );
            Ok(order)
        })
    }

    /// Change the workshop profile: `change` edits the stored profile, so the profile
    /// form (its details, saved together) and pricing (each value as it is entered)
    /// never overwrite each other's fields. Nothing is stored if the result is invalid.
    pub fn update_profile<F>(
        &self,
        change: F,
    ) -> impl Future<Output = Result<WorkshopProfile>> + 'static + use<F>
    where
        F: FnOnce(&mut WorkshopProfile) + 'static,
    {
        self.request(Area::Workshop, move |inner, clock| {
            let mut profile = inner.data.profile.clone();
            change(&mut profile);
            if profile.name.trim().is_empty() {
                return Err(BackendError::Refused {
                    field: "name",
                    reason: Reason::NoName,
                });
            }
            if profile.hourly_rate <= 0 {
                return Err(BackendError::Refused {
                    field: "rate",
                    reason: Reason::NoRate,
                });
            }
            inner.data.profile = profile.clone();
            inner.log(clock.utc, Subject::Workshop, Event::ProfileSaved);
            Ok(profile)
        })
    }

    /// Replace a customer's notes.
    pub fn save_notes(
        &self,
        id: CustomerId,
        notes: String,
    ) -> impl Future<Output = Result<Customer>> + 'static + use<> {
        self.request(Area::Customers, move |inner, _| {
            let customer = inner
                .data
                .customers
                .iter_mut()
                .find(|c| c.id == id)
                .ok_or(BackendError::NotFound(Gone::Customer(id)))?;
            customer.notes = notes;
            Ok(customer.clone())
        })
    }

    /// Set a product's price by hand, or with `None` let it follow the suggestion.
    pub fn set_product_price(
        &self,
        id: ProductId,
        price: Option<Cents>,
    ) -> impl Future<Output = Result<Product>> + 'static + use<> {
        self.request(Area::Workshop, move |inner, clock| {
            if price.is_some_and(|p| p <= 0) {
                return Err(BackendError::Invalid(Reason::PriceNotPositive));
            }
            let product = inner
                .data
                .products
                .iter_mut()
                .find(|p| p.id == id)
                .ok_or(BackendError::NotFound(Gone::Product(id)))?;
            product.price = price;
            let product = product.clone();
            inner.log(
                clock.utc,
                Subject::Workshop,
                Event::ProductPriced {
                    product: product.name.clone(),
                },
            );
            Ok(product)
        })
    }

    /// Take a new order, as a draft, at the products' list prices.
    pub fn create_order(
        &self,
        order: NewOrder,
    ) -> impl Future<Output = Result<Order>> + 'static + use<> {
        self.request(Area::Orders, move |inner, clock| {
            let data = &inner.data;
            let customer = data
                .customer(order.customer)
                .ok_or(BackendError::NotFound(Gone::Customer(order.customer)))?;
            if order.lines.is_empty() {
                return Err(BackendError::Invalid(Reason::NoLines));
            }
            if order.due <= clock.utc {
                return Err(BackendError::Refused {
                    field: "due",
                    reason: Reason::DueNotAfterToday,
                });
            }
            let lines = order
                .lines
                .iter()
                .map(|&(id, quantity)| {
                    let product = data
                        .product(id)
                        .ok_or(BackendError::NotFound(Gone::Product(id)))?;
                    Ok(OrderLine {
                        product: id,
                        quantity,
                        unit_price: data.list_price(product),
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            let number = data
                .orders
                .iter()
                .map(|o| o.number)
                .chain(inner.deleted.iter().map(|(o, _)| o.number))
                .max()
                .unwrap_or(1_000)
                + 1;
            let event = Event::OrderTaken {
                number,
                customer: customer.name.clone(),
            };
            let new = Order {
                number,
                customer: order.customer,
                lines,
                status: OrderStatus::Draft,
                due: order.due,
                created: clock.utc,
                updated: clock.utc,
            };
            inner.data.orders.push(new.clone());
            inner.log(clock.utc, Subject::Order(number), event);
            Ok(new)
        })
    }

    /// Delete the workshop's records for good: orders, customers, materials,
    /// suppliers and products. The profile stays, to start again.
    pub fn delete_workshop(&self) -> impl Future<Output = Result<()>> + 'static + use<> {
        self.request(Area::Workshop, |inner, _| {
            let data = &mut inner.data;
            data.orders.clear();
            data.customers.clear();
            data.materials.clear();
            data.suppliers.clear();
            data.products.clear();
            data.activity.clear();
            inner.deleted.clear();
            Ok(())
        })
    }

    /// The records at hand, at once: what the app's local index holds.
    pub fn index(&self) -> Index {
        let inner = self.inner.borrow();
        let data = &inner.data;
        let mut index = Index {
            orders: data
                .orders
                .iter()
                .rev()
                .map(|o| (o.number, data.customer_name(o.customer), o.status))
                .collect(),
            customers: data
                .customers
                .iter()
                .map(|c| (c.id, c.name.clone(), c.town.clone()))
                .collect(),
            suppliers: data
                .suppliers
                .iter()
                .map(|s| (s.id, s.name.clone(), s.town.clone()))
                .collect(),
            materials: data
                .materials
                .iter()
                .map(|m| (m.id, m.name.clone(), m.category))
                .collect(),
            products: data
                .products
                .iter()
                .map(|p| (p.id, p.name.clone(), data.list_price(p)))
                .collect(),
        };
        index.customers.sort_by(|a, b| a.1.cmp(&b.1));
        index
    }
}

impl Inner {
    fn latency(&mut self) -> Duration {
        match self.simulate.latency {
            Latency::None => Duration::ZERO,
            Latency::Slow => Latency::SLOW,
            Latency::Normal => {
                // xorshift64: varied, and the same run to run.
                self.rng ^= self.rng << 13;
                self.rng ^= self.rng >> 7;
                self.rng ^= self.rng << 17;
                let (from, to) = (*Latency::NORMAL_MS.start(), *Latency::NORMAL_MS.end());
                Duration::from_millis(from + self.rng % (to - from + 1))
            }
        }
    }

    fn log(&mut self, at: DateTime<Utc>, subject: Subject, event: Event) {
        self.data
            .activity
            .insert(0, Activity { at, subject, event });
    }

    fn overview(&self, now: DateTime<Utc>) -> Overview {
        let orders = &self.data.orders;
        let week = now + chrono::Duration::days(7);
        let month_start = |at: DateTime<Utc>| {
            Utc.with_ymd_and_hms(at.year(), at.month(), 1, 0, 0, 0)
                .single()
                .unwrap_or(at)
        };
        let this_month = month_start(now);
        let mut months: Vec<(DateTime<Utc>, Cents)> = Vec::new();
        let mut start = this_month;
        for _ in 0..6 {
            months.push((start, 0));
            start = month_start(start - chrono::Duration::days(1));
        }
        months.reverse();
        for order in orders.iter().filter(|o| o.status == OrderStatus::Delivered) {
            if let Some(slot) = months.iter_mut().rev().find(|(m, _)| order.updated >= *m) {
                slot.1 += order.total();
            }
        }
        let below = below_reorder(&self.data);
        // Open at `at`: taken by then, and still open or moved on only since.
        let open_at = |at: DateTime<Utc>| {
            orders
                .iter()
                .filter(|o| o.created <= at && (o.status.is_open() || o.updated > at))
                .count()
        };
        let open_by_week = (0..8)
            .rev()
            .map(|weeks| open_at(now - chrono::Duration::weeks(weeks)))
            .collect();
        let weeks = self
            .data
            .materials
            .iter()
            .map(|m| m.history.len())
            .max()
            .unwrap_or(0);
        let stock_by_week = (0..weeks)
            .map(|week| {
                let value = self
                    .data
                    .materials
                    .iter()
                    .map(|m| {
                        let at = week + m.history.len() - weeks;
                        i64::from(m.history.get(at).copied().unwrap_or(0)) * m.unit_price
                    })
                    .sum();
                let at = now - chrono::Duration::weeks((weeks - 1 - week) as i64);
                (at, value)
            })
            .collect();
        Overview {
            open: orders.iter().filter(|o| o.status.is_open()).count(),
            open_by_week,
            stock_by_week,
            ready: orders
                .iter()
                .filter(|o| o.status == OrderStatus::Ready)
                .count(),
            late: orders.iter().filter(|o| o.is_late(now)).count(),
            due_this_week: orders
                .iter()
                .filter(|o| o.status != OrderStatus::Delivered && o.due >= now && o.due < week)
                .count(),
            revenue_this_month: months.last().map_or(0, |m| m.1),
            revenue_by_month: months,
            below_reorder: below,
            activity: self.data.activity.iter().take(8).cloned().collect(),
        }
    }
}

fn below_reorder(data: &Data) -> Vec<Material> {
    let mut below: Vec<Material> = data
        .materials
        .iter()
        .filter(|m| m.below_reorder())
        .cloned()
        .collect();
    below.sort_by_key(|m| (m.stock * 100 / m.reorder_level.max(1), m.id));
    below
}

fn order_gone(number: OrderNumber) -> BackendError {
    BackendError::NotFound(Gone::Order(number))
}

fn order_row(data: &Data, order: &Order, now: DateTime<Utc>) -> OrderRow {
    OrderRow {
        number: order.number,
        customer: data.customer_name(order.customer),
        status: order.status,
        due: order.due,
        total: order.total(),
        updated: order.updated,
        late: order.is_late(now),
        days_late: if order.is_late(now) {
            (now - order.due).num_days().max(1)
        } else {
            0
        },
        due_in_days: (order.due - now).num_seconds() as f64 / 86_400.,
    }
}

fn customer_stats(data: &Data, id: CustomerId) -> CustomerStats {
    let orders = data.orders.iter().filter(|o| o.customer == id);
    CustomerStats {
        orders: orders.clone().count(),
        spent: orders
            .clone()
            .filter(|o| o.status == OrderStatus::Delivered)
            .map(Order::total)
            .sum(),
        last_order: orders.map(|o| o.created).max(),
    }
}

fn customer_row(data: &Data, customer: &Customer) -> CustomerRow {
    let stats = customer_stats(data, customer.id);
    CustomerRow {
        customer: customer.clone(),
        orders: stats.orders,
        spent: stats.spent,
        last_order: stats.last_order,
    }
}
