//! Seed data: 60 materials in 6 categories, 12 suppliers, 40 customers, 15 products
//! and 120 orders over the last six months, the same every time for the same "now".

use chrono::{DateTime, Duration, Utc};
use veelume_kit::icons::Icon;

use super::{
    Activity, Category, Customer, Data, Event, Material, Order, OrderLine, OrderStatus, Product,
    Subject, Supplier, Unit, Usage, WorkshopProfile,
};

/// SplitMix64: small, fast, and the same sequence on every machine.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number in `from..to` (`to` exclusive).
    fn range(&mut self, from: u32, to: u32) -> u32 {
        from + (self.next() % u64::from(to - from)) as u32
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.range(0, items.len() as u32) as usize]
    }

    fn chance(&mut self, percent: u32) -> bool {
        self.range(0, 100) < percent
    }
}

/// name, unit, price in cents, typical stock, glyph.
type MaterialSpec = (&'static str, Unit, i64, u32);

const MATERIALS: [(Category, Option<Icon>, [MaterialSpec; 10]); 6] = [
    (
        Category::Timber,
        None,
        [
            ("Oak board 27 mm", Unit::Metre, 2_450, 120),
            ("Walnut board 27 mm", Unit::Metre, 4_180, 60),
            ("Ash board 22 mm", Unit::Metre, 1_920, 90),
            ("Beech board 22 mm", Unit::Metre, 1_640, 80),
            ("Cherry board 20 mm", Unit::Metre, 3_350, 40),
            ("Maple board 22 mm", Unit::Metre, 2_780, 50),
            ("Pine board 18 mm", Unit::Metre, 690, 200),
            ("Douglas fir beam 70 mm", Unit::Metre, 1_280, 60),
            ("Oak dowel 12 mm", Unit::Metre, 310, 150),
            ("Sapele board 25 mm", Unit::Metre, 2_960, 45),
        ],
    ),
    (
        Category::SheetGoods,
        None,
        [
            ("Birch plywood 18 mm", Unit::Piece, 8_900, 30),
            ("Birch plywood 12 mm", Unit::Piece, 6_450, 30),
            ("Birch plywood 6 mm", Unit::Piece, 3_890, 25),
            ("MDF 18 mm", Unit::Piece, 3_150, 40),
            ("MDF 9 mm", Unit::Piece, 2_080, 30),
            ("Oak veneered MDF 19 mm", Unit::Piece, 9_600, 15),
            ("Walnut veneered plywood 18 mm", Unit::Piece, 14_200, 10),
            ("Hardboard 3 mm", Unit::Piece, 1_150, 40),
            ("OSB 15 mm", Unit::Piece, 2_490, 20),
            ("Poplar plywood 15 mm", Unit::Piece, 5_200, 20),
        ],
    ),
    (
        Category::Hardware,
        Some(Icon::Settings),
        [
            ("Soft-close hinge 35 mm", Unit::Piece, 480, 160),
            ("Drawer runner 450 mm", Unit::Piece, 1_890, 60),
            ("Brass knob 30 mm", Unit::Piece, 650, 80),
            ("Steel bar handle 160 mm", Unit::Piece, 590, 80),
            ("Table leg plate", Unit::Piece, 420, 60),
            ("Bed bolt 150 mm", Unit::Piece, 310, 60),
            ("Cam lock 15 mm", Unit::Piece, 45, 400),
            ("Leather drawer pull", Unit::Piece, 1_250, 40),
            ("Castor 50 mm", Unit::Piece, 380, 48),
            ("Shelf support", Unit::Piece, 25, 600),
        ],
    ),
    (
        Category::Fixings,
        None,
        [
            ("Wood screws 4 x 40 mm", Unit::Pack, 1_290, 30),
            ("Wood screws 3.5 x 25 mm", Unit::Pack, 990, 30),
            ("Confirmat screws 7 x 50 mm", Unit::Pack, 1_640, 15),
            ("Beech biscuits no. 20", Unit::Pack, 1_180, 20),
            ("Fluted dowel pins 8 mm", Unit::Pack, 720, 25),
            ("Pocket screws 32 mm", Unit::Pack, 1_450, 20),
            ("Brad nails 25 mm", Unit::Pack, 860, 20),
            ("Corner braces", Unit::Pack, 1_320, 15),
            ("Threaded inserts M6", Unit::Pack, 1_980, 12),
            ("Beech tenons 6 x 40 mm", Unit::Pack, 2_250, 12),
        ],
    ),
    (
        Category::Finishes,
        Some(Icon::Appearance),
        [
            ("Hardwax oil, clear", Unit::Litre, 3_490, 20),
            ("Hardwax oil, white", Unit::Litre, 3_690, 10),
            ("Danish oil", Unit::Litre, 2_150, 15),
            ("Water-based lacquer, matt", Unit::Litre, 2_890, 20),
            ("Shellac sanding sealer", Unit::Litre, 2_440, 8),
            ("Beeswax polish", Unit::Kilogram, 3_100, 6),
            ("Wood stain, walnut", Unit::Litre, 1_890, 10),
            ("Wood stain, ebony", Unit::Litre, 1_890, 8),
            ("White primer", Unit::Litre, 1_590, 12),
            ("Wood glue D3", Unit::Kilogram, 1_120, 25),
        ],
    ),
    (
        Category::Upholstery,
        None,
        [
            ("Wool fabric, charcoal", Unit::Metre, 3_900, 30),
            ("Linen fabric, natural", Unit::Metre, 2_850, 30),
            ("Velvet fabric, green", Unit::Metre, 4_400, 20),
            ("Cotton canvas", Unit::Metre, 1_450, 40),
            ("Leather hide, tan", Unit::SquareMetre, 6_800, 12),
            ("Seat foam 50 mm", Unit::SquareMetre, 2_300, 20),
            ("Jute webbing 50 mm", Unit::Metre, 180, 150),
            ("Polyester wadding", Unit::Metre, 420, 60),
            ("Piping cord", Unit::Metre, 90, 200),
            ("Upholstery tacks", Unit::Pack, 690, 20),
        ],
    ),
];

/// name, town, contact, email, lead time, the categories it supplies.
type SupplierSpec = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    u32,
    &'static [Category],
);

const SUPPLIERS: [SupplierSpec; 12] = [
    (
        "Alder Lane Timber",
        "Coldbrook",
        "Ruth Pennick",
        "orders@alderlane.example",
        5,
        &[Category::Timber],
    ),
    (
        "Coldbrook Sawmill",
        "Coldbrook",
        "Tomas Wray",
        "mill@coldbrook.example",
        8,
        &[Category::Timber],
    ),
    (
        "Greyfield Panels",
        "Greyfield",
        "Anika Moss",
        "sales@greyfield.example",
        4,
        &[Category::SheetGoods],
    ),
    (
        "Riverside Board Supply",
        "Easterby",
        "Colm Hart",
        "hello@riversideboard.example",
        3,
        &[Category::SheetGoods],
    ),
    (
        "Marsh Road Hardware",
        "Millbrook",
        "Petra Lind",
        "trade@marshroad.example",
        2,
        &[Category::Hardware],
    ),
    (
        "Stonebridge Ironmongery",
        "Stonebridge",
        "Hugo Fenn",
        "shop@stonebridge.example",
        6,
        &[Category::Hardware],
    ),
    (
        "Pinfold Fixings",
        "Harwood",
        "Nell Archer",
        "orders@pinfold.example",
        2,
        &[Category::Fixings],
    ),
    (
        "Hollow Oak Supplies",
        "Fairhaven",
        "Idris Cole",
        "supplies@hollowoak.example",
        4,
        &[Category::Fixings, Category::Hardware],
    ),
    (
        "Linden Finishes",
        "Kingsmere",
        "Mara Vos",
        "finishes@linden.example",
        3,
        &[Category::Finishes],
    ),
    (
        "Quarry Hill Coatings",
        "Oakridge",
        "Saul Brent",
        "coatings@quarryhill.example",
        5,
        &[Category::Finishes],
    ),
    (
        "Weaver's Yard Textiles",
        "Westholme",
        "Elin Rowe",
        "yard@weaversyard.example",
        7,
        &[Category::Upholstery],
    ),
    (
        "Bramble Upholstery Supply",
        "Brackenfield",
        "Joss Tate",
        "orders@bramble.example",
        4,
        &[Category::Upholstery],
    ),
];

const TOWNS: [&str; 8] = [
    "Millbrook",
    "Easterby",
    "Harwood",
    "Fairhaven",
    "Kingsmere",
    "Oakridge",
    "Westholme",
    "Brackenfield",
];

const FIRST: [&str; 20] = [
    "Mira", "Jonas", "Ada", "Felix", "Greta", "Owen", "Lena", "Bram", "Tilda", "Rafael", "Ines",
    "Callum", "Freya", "Milo", "Hanna", "Theo", "Ivy", "Emil", "Nora", "Silas",
];

const LAST: [&str; 20] = [
    "Holt",
    "Brennan",
    "Kovac",
    "Lindqvist",
    "Marsh",
    "Okafor",
    "Petit",
    "Quinn",
    "Rask",
    "Sutton",
    "Thorne",
    "Varga",
    "Whitlock",
    "Yates",
    "Abbott",
    "Byrne",
    "Castell",
    "Dunmore",
    "Ellery",
    "Fairley",
];

/// Customers that are businesses rather than people.
const BUSINESSES: [&str; 8] = [
    "The Copper Kettle Cafe",
    "Fairhaven Dental Practice",
    "Kingsmere Library",
    "Old Mill Guesthouse",
    "Harwood Primary School",
    "Oakridge Yoga Studio",
    "Westholme Parish Hall",
    "Easterby Bookshop",
];

const NOTES: [&str; 6] = [
    "Prefers delivery on Saturdays.",
    "Pays on collection. Ask about the matching chairs next time.",
    "Narrow staircase: deliver flat packed and assemble on site.",
    "Wants oil finishes only, no lacquer.",
    "Referred by a neighbour. Keen on walnut.",
    "",
];

/// name, minutes per unit, materials (index into the flattened list, quantity).
type ProductSpec = (&'static str, u32, &'static [(usize, u32)]);

const PRODUCTS: [ProductSpec; 15] = [
    (
        "Oak dining table",
        1_440,
        &[(0, 14), (40, 1), (49, 1), (24, 1)],
    ),
    ("Walnut coffee table", 720, &[(1, 6), (40, 1), (30, 1)]),
    ("Birch bookshelf", 360, &[(10, 2), (29, 8), (31, 1)]),
    (
        "Bedside cabinet",
        480,
        &[(11, 1), (21, 1), (22, 1), (49, 1)],
    ),
    (
        "Walnut sideboard",
        1_680,
        &[(16, 2), (1, 4), (20, 4), (27, 4)],
    ),
    (
        "Ash writing desk",
        960,
        &[(2, 8), (21, 2), (23, 2), (43, 1)],
    ),
    (
        "Upholstered dining chair",
        540,
        &[(0, 3), (50, 1), (55, 1), (56, 4)],
    ),
    ("Pine bench", 240, &[(6, 5), (30, 1), (42, 1)]),
    ("Oak wardrobe", 2_160, &[(15, 4), (20, 6), (21, 2), (49, 2)]),
    (
        "Chest of drawers",
        1_200,
        &[(10, 2), (21, 6), (22, 6), (43, 1)],
    ),
    ("Kitchen stool", 180, &[(3, 3), (31, 1), (42, 1)]),
    ("Media unit", 720, &[(13, 2), (20, 4), (23, 2), (48, 1)]),
    ("Shoe rack", 150, &[(6, 4), (39, 1)]),
    ("Floating wall shelf", 90, &[(9, 1), (38, 1), (42, 1)]),
    (
        "Linen armchair",
        1_320,
        &[(3, 4), (51, 4), (55, 2), (57, 4), (58, 8)],
    ),
];

pub(super) fn seed(now: DateTime<Utc>) -> Data {
    let mut rng = Rng(0x5eed_b0a2_d000_0001);
    let suppliers = suppliers();
    let materials = materials(&mut rng, &suppliers, now);
    let products = products(&materials);
    let customers = customers(&mut rng, now);
    let profile = WorkshopProfile {
        name: "Workbench Furniture".into(),
        address: "4 Tanners Yard, Millbrook".into(),
        email: "hello@workbench.example".into(),
        hourly_rate: 5_200,
        opened: chrono::NaiveDate::from_ymd_opt(2014, 3, 3).unwrap_or_default(),
        country: "gb".into(),
        notes: String::new(),
        overhead_percent: 18,
        margin_percent: 25,
    };
    let mut orders = archive(&customers, &products, now);
    orders.extend(orders_of(&mut rng, &customers, &products, now));
    let activity = activity(&orders, &customers, &materials, now);
    let mut customers = customers;
    customers.push(newcomer(now));
    // Most prices follow the suggestion; every third was set by hand, to the order
    // prices of the last review.
    let products = products
        .into_iter()
        .map(|p| Product {
            price: p.price.filter(|_| p.id % 3 == 0),
            ..p
        })
        .collect();
    Data {
        materials,
        suppliers,
        customers,
        products,
        orders,
        profile,
        activity,
    }
}

fn suppliers() -> Vec<Supplier> {
    SUPPLIERS
        .iter()
        .zip(1..)
        .map(|(&(name, town, contact, email, lead, _), id)| Supplier {
            id,
            name: name.into(),
            town: town.into(),
            contact: contact.into(),
            email: email.into(),
            lead_time_days: lead,
        })
        .collect()
}

fn materials(rng: &mut Rng, suppliers: &[Supplier], now: DateTime<Utc>) -> Vec<Material> {
    let mut out = Vec::new();
    for (category, icon, specs) in MATERIALS {
        let sources: Vec<u32> = SUPPLIERS
            .iter()
            .zip(suppliers)
            .filter(|((.., cats), _)| cats.contains(&category))
            .map(|(_, s)| s.id)
            .collect();
        for (name, unit, price, typical) in specs {
            let id = out.len() as u32 + 1;
            let reorder_level = (typical / 4).max(2);
            // About one in seven is below its reorder level.
            let stock = if rng.chance(15) {
                rng.range(0, reorder_level)
            } else {
                rng.range(reorder_level, typical + typical / 2)
            };
            let history = history(rng, stock, typical);
            out.push(Material {
                id,
                name: name.into(),
                category,
                unit,
                stock,
                reorder_level,
                unit_price: price,
                supplier: *rng.pick(&sources),
                last_delivery: now - Duration::hours(i64::from(rng.range(6, 24 * 60))),
                history,
                icon,
                // Counted this morning, one shelf after another.
                counted: now - Duration::minutes(150 + i64::from(id) * 2),
            });
        }
    }
    out
}

/// Twelve weeks of stock ending at `stock`: used down, topped up by deliveries.
fn history(rng: &mut Rng, stock: u32, typical: u32) -> Vec<u32> {
    let mut points = vec![stock];
    let mut level = stock;
    for _ in 1..12 {
        // Walking back in time: before a week's use there was more; before a
        // delivery, less.
        if rng.chance(25) {
            level = level.saturating_sub(rng.range(typical / 4, typical / 2 + 1));
        } else {
            level += rng.range(0, typical / 8 + 2);
        }
        points.push(level);
    }
    points.reverse();
    points
}

fn products(materials: &[Material]) -> Vec<Product> {
    let rate = 5_200;
    PRODUCTS
        .iter()
        .zip(1..)
        .map(|(&(name, minutes, uses), id)| {
            let usage: Vec<Usage> = uses
                .iter()
                .map(|&(index, quantity)| Usage {
                    material: materials[index].id,
                    quantity,
                })
                .collect();
            let mut product = Product {
                id,
                name: name.into(),
                materials: usage,
                minutes,
                price: None,
            };
            // Priced when last reviewed (what past orders were taken at): cost plus
            // about 45 %, to the next 10 euros.
            let cost = product.material_cost(materials) + rate * i64::from(minutes) / 60;
            product.price = Some((cost * 145 / 100 + 999) / 1_000 * 1_000);
            product
        })
        .collect()
}

fn customers(rng: &mut Rng, now: DateTime<Utc>) -> Vec<Customer> {
    (1..=40u32)
        .map(|id| {
            let business = id % 5 == 0;
            let name = if business {
                BUSINESSES[(id / 5 - 1) as usize].to_string()
            } else {
                let first = FIRST[(id as usize * 7) % FIRST.len()];
                let last = LAST[(id as usize * 3 + id as usize / 20) % LAST.len()];
                format!("{first} {last}")
            };
            let town = rng.pick(&TOWNS).to_string();
            let contact = if rng.chance(50) {
                format!(
                    "0{} {:06}",
                    rng.range(1_200, 1_999),
                    rng.range(100_000, 999_999)
                )
            } else {
                let handle: String = name
                    .to_lowercase()
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric())
                    .collect();
                format!("{handle}@mail.example")
            };
            Customer {
                id,
                name,
                town,
                contact,
                notes: rng.pick(&NOTES).to_string(),
                since: now - Duration::days(i64::from(rng.range(200, 1_500))),
            }
        })
        .collect()
}

/// A customer who came by this week and has not ordered yet: drawn from no
/// sequence, so the rest of the seed is the same with or without them.
fn newcomer(now: DateTime<Utc>) -> Customer {
    Customer {
        id: 41,
        name: "Nadia Okafor".into(),
        town: "Millbrook".into(),
        contact: "nadia.okafor@mail.example".into(),
        notes: String::new(),
        since: now - Duration::days(3),
    }
}

/// The customer with no orders yet.
#[cfg(test)]
pub const NEWCOMER: u32 = 41;

/// How many delivered orders from more than a year ago the seed keeps: what "Delete
/// delivered orders older than a year" finds.
pub const ARCHIVED: usize = 18;

/// Delivered orders from more than a year ago, numbered below the recent ones. Drawn
/// from a sequence of their own, so the recent data is the same with or without them.
fn archive(customers: &[Customer], products: &[Product], now: DateTime<Utc>) -> Vec<Order> {
    let mut rng = Rng(0x5eed_a2c4_1fe0_0002);
    let mut ages: Vec<u32> = (0..ARCHIVED).map(|_| rng.range(420, 720)).collect();
    ages.sort_unstable_by(|a, b| b.cmp(a));
    ages.into_iter()
        .zip(1_001 - ARCHIVED as u32..)
        .map(|(age_days, number)| {
            let created = now - Duration::days(i64::from(age_days)) - Duration::hours(4);
            let lines = (0..rng.range(1, 3))
                .map(|_| {
                    let product = rng.pick(products);
                    OrderLine {
                        product: product.id,
                        quantity: rng.range(1, 3),
                        unit_price: product.price.unwrap_or_default(),
                    }
                })
                .collect();
            Order {
                number,
                customer: rng.pick(customers).id,
                lines,
                status: OrderStatus::Delivered,
                due: created + Duration::days(i64::from(rng.range(14, 43))),
                created,
                updated: created + Duration::days(i64::from(rng.range(18, 50))),
            }
        })
        .collect()
}

fn orders_of(
    rng: &mut Rng,
    customers: &[Customer],
    products: &[Product],
    now: DateTime<Utc>,
) -> Vec<Order> {
    // Creation times over the last 182 days, oldest first.
    let mut ages: Vec<u32> = (0..120).map(|_| rng.range(0, 182 * 24)).collect();
    ages.sort_unstable_by(|a, b| b.cmp(a));
    ages.into_iter()
        .zip(1_001..)
        .map(|(age_hours, number)| {
            let created = now - Duration::hours(i64::from(age_hours)) - Duration::minutes(30);
            let lines = (0..rng.range(1, 4))
                .map(|_| {
                    let product = rng.pick(products);
                    let quantity = if product.name.contains("dining chair")
                        || product.name.contains("stool")
                    {
                        rng.range(2, 9)
                    } else {
                        rng.range(1, 3)
                    };
                    OrderLine {
                        product: product.id,
                        quantity,
                        unit_price: product.price.unwrap_or_default(),
                    }
                })
                .collect();
            let days = age_hours / 24;
            let status = match days {
                d if d > 60 => OrderStatus::Delivered,
                d if d > 30 => *rng.pick(&[
                    OrderStatus::Delivered,
                    OrderStatus::Delivered,
                    OrderStatus::Ready,
                ]),
                d if d > 10 => *rng.pick(&[
                    OrderStatus::InProgress,
                    OrderStatus::InProgress,
                    OrderStatus::Ready,
                    OrderStatus::Delivered,
                ]),
                _ => *rng.pick(&[
                    OrderStatus::Draft,
                    OrderStatus::Confirmed,
                    OrderStatus::Confirmed,
                    OrderStatus::InProgress,
                ]),
            };
            let due = created + Duration::days(i64::from(rng.range(14, 43)));
            let worked = Duration::hours(i64::from(rng.range(0, age_hours.max(1))));
            Order {
                number,
                customer: rng.pick(customers).id,
                lines,
                status,
                due,
                created,
                updated: (created + worked).min(now),
            }
        })
        .collect()
}

fn activity(
    orders: &[Order],
    customers: &[Customer],
    materials: &[Material],
    now: DateTime<Utc>,
) -> Vec<Activity> {
    let name = |id| {
        customers
            .iter()
            .find(|c| c.id == id)
            .map_or_else(String::new, |c| c.name.clone())
    };
    let mut out: Vec<Activity> = orders
        .iter()
        .rev()
        .take(30)
        .flat_map(|o| {
            let created = Activity {
                at: o.created,
                subject: Subject::Order(o.number),
                event: Event::OrderTaken {
                    number: o.number,
                    customer: name(o.customer),
                },
            };
            let moved =
                (o.updated > o.created && o.status != OrderStatus::Draft).then_some(Activity {
                    at: o.updated,
                    subject: Subject::Order(o.number),
                    event: Event::OrderMoved {
                        number: o.number,
                        status: o.status,
                    },
                });
            std::iter::once(created).chain(moved)
        })
        .collect();
    out.extend(
        materials
            .iter()
            .filter(|m| now - m.last_delivery < Duration::days(14))
            .map(|m| Activity {
                at: m.last_delivery,
                subject: Subject::Material(m.id),
                event: Event::Delivered {
                    material: m.name.clone(),
                },
            }),
    );
    out.sort_by_key(|a| std::cmp::Reverse(a.at));
    out
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone as _;

    use super::*;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, 16, 9, 30, 0).unwrap()
    }

    #[test]
    fn seed_has_the_promised_counts() {
        let data = seed(now());
        assert_eq!(data.materials.len(), 60);
        assert_eq!(data.suppliers.len(), 12);
        assert_eq!(data.customers.len(), 41);
        assert_eq!(data.products.len(), 15);
        assert_eq!(data.orders.len(), 120 + ARCHIVED);
        let year_ago = now() - Duration::days(365);
        assert_eq!(
            data.orders
                .iter()
                .filter(|o| o.status == OrderStatus::Delivered && o.updated < year_ago)
                .count(),
            ARCHIVED
        );
        assert!(
            data.orders.windows(2).all(|w| w[0].number < w[1].number),
            "numbered in order"
        );
        for category in Category::ALL {
            let n = data
                .materials
                .iter()
                .filter(|m| m.category == category)
                .count();
            assert_eq!(
                n,
                10,
                "{}",
                category.name(veelume_kit::l10n::Texts::new(veelume_kit::l10n::Locale::EN))
            );
        }
    }

    #[test]
    fn seed_is_deterministic() {
        assert_eq!(seed(now()), seed(now()));
    }

    #[test]
    fn orders_span_six_months_and_every_status() {
        let data = seed(now());
        let recent = data.orders.iter().filter(|o| o.number >= 1_001);
        let oldest = recent.map(|o| o.created).min().unwrap();
        assert!(now() - oldest > Duration::days(150));
        assert!(now() - oldest <= Duration::days(183));
        for status in OrderStatus::ALL {
            assert!(data.orders.iter().any(|o| o.status == status), "{status:?}");
        }
        assert!(data.materials.iter().any(Material::below_reorder));
        assert!(
            data.suppliers
                .iter()
                .all(|s| data.materials.iter().any(|m| m.supplier == s.id))
        );
    }

    #[test]
    fn product_recipes_point_at_sensible_materials() {
        let data = seed(now());
        let table = &data.products[0];
        assert_eq!(table.name, "Oak dining table");
        assert_eq!(
            data.material(table.materials[0].material).unwrap().name,
            "Oak board 27 mm"
        );
        let armchair = data
            .products
            .iter()
            .find(|p| p.name == "Linen armchair")
            .unwrap();
        let fabric = data.material(armchair.materials[1].material).unwrap();
        assert_eq!(fabric.category, Category::Upholstery);
    }
}
