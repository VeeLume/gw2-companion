//! Icons named by what they mean, drawn with [Phosphor](https://phosphoricons.com).
//!
//! A view says [`Icon::Refresh`], not which glyph draws it: the glyph behind a meaning
//! can change in one place. Every icon has two weights: [`IconWeight::Regular`] for
//! most uses, [`IconWeight::Fill`] for the selected nav item and status icons. Sizes
//! are [`IconSize::Text`] (16 px, in text and rows) and [`IconSize::Control`] (20 px in
//! nav, toolbars and buttons; 16 px at compact density).
//!
//! The glyphs are bundled with the kit (`assets/phosphor`, MIT, fetched by
//! `assets/phosphor/fetch.sh`). [`Assets`] serves them, and also serves them under the
//! Lucide paths gpui-component's own parts ask for, so inputs, selects, checkboxes and
//! dialogs draw Phosphor too; a Lucide icon without a Phosphor equivalent is served
//! from the Lucide set.

use std::borrow::Cow;

use crate::Density;
use crate::gpui::assets::{AllAssets, IconName};
use crate::gpui::{AssetSource, Pixels, Result, SharedString, px};

/// Regular (outlined) or fill (solid): the selected nav item and status icons use fill.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum IconWeight {
    #[default]
    Regular,
    Fill,
}

/// How large an icon is drawn: by where it sits, resolved against the density.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum IconSize {
    /// In text and rows: 16 px.
    #[default]
    Text,
    /// In nav, toolbars and buttons: 20 px, 16 px at compact density.
    Control,
    /// A size of its own, whatever the density.
    Exact(Pixels),
}

impl IconSize {
    pub fn px(self, density: Density) -> Pixels {
        match (self, density) {
            (Self::Exact(size), _) => size,
            (Self::Control, Density::Comfortable) => px(20.),
            (Self::Text | Self::Control, _) => px(16.),
        }
    }
}

impl From<Pixels> for IconSize {
    fn from(size: Pixels) -> Self {
        Self::Exact(size)
    }
}

/// Declares the bundled Phosphor glyphs: one variant per file pair under
/// `assets/phosphor/{regular,fill}`. A name without its files does not compile.
macro_rules! glyphs {
    ($($variant:ident = $name:literal,)*) => {
        /// A bundled Phosphor glyph. Views name an [`Icon`]; this is what draws it.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub(crate) enum Glyph {
            $($variant,)*
        }

        impl Glyph {
            pub(crate) const ALL: &[Self] = &[$(Self::$variant,)*];

            /// Phosphor's name for it, as in `glyphs.txt`.
            pub(crate) fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)*
                }
            }

            /// The asset path [`Assets`] serves it at.
            pub(crate) fn path(self, weight: IconWeight) -> &'static str {
                match (self, weight) {
                    $(
                        (Self::$variant, IconWeight::Regular) =>
                            concat!("phosphor/regular/", $name, ".svg"),
                        (Self::$variant, IconWeight::Fill) =>
                            concat!("phosphor/fill/", $name, "-fill.svg"),
                    )*
                }
            }

            fn svg(self, weight: IconWeight) -> &'static [u8] {
                match (self, weight) {
                    $(
                        (Self::$variant, IconWeight::Regular) => include_bytes!(concat!(
                            env!("CARGO_MANIFEST_DIR"), "/assets/phosphor/regular/", $name, ".svg"
                        )),
                        (Self::$variant, IconWeight::Fill) => include_bytes!(concat!(
                            env!("CARGO_MANIFEST_DIR"), "/assets/phosphor/fill/", $name, "-fill.svg"
                        )),
                    )*
                }
            }
        }
    };
}

glyphs! {
    ArrowClockwise = "arrow-clockwise",
    ArrowCounterClockwise = "arrow-counter-clockwise",
    ArrowDown = "arrow-down",
    ArrowLeft = "arrow-left",
    ArrowRight = "arrow-right",
    ArrowSquareOut = "arrow-square-out",
    ArrowUUpLeft = "arrow-u-up-left",
    ArrowUUpRight = "arrow-u-up-right",
    ArrowUp = "arrow-up",
    ArrowsClockwise = "arrows-clockwise",
    ArrowsDownUp = "arrows-down-up",
    Asterisk = "asterisk",
    Backspace = "backspace",
    Bell = "bell",
    BookOpen = "book-open",
    Buildings = "buildings",
    Calculator = "calculator",
    CalendarBlank = "calendar-blank",
    CaretDown = "caret-down",
    CaretLeft = "caret-left",
    CaretRight = "caret-right",
    CaretUp = "caret-up",
    CaretUpDown = "caret-up-down",
    ChartPie = "chart-pie",
    Check = "check",
    CheckCircle = "check-circle",
    CircleNotch = "circle-notch",
    Clock = "clock",
    Coins = "coins",
    Columns = "columns",
    Copy = "copy",
    CopySimple = "copy-simple",
    CornersIn = "corners-in",
    CornersOut = "corners-out",
    Cpu = "cpu",
    DotsThree = "dots-three",
    DotsThreeVertical = "dots-three-vertical",
    Eye = "eye",
    EyeSlash = "eye-slash",
    Export = "export",
    File = "file",
    FileText = "file-text",
    Folder = "folder",
    FolderOpen = "folder-open",
    Funnel = "funnel",
    Gear = "gear",
    GearSix = "gear-six",
    GithubLogo = "github-logo",
    Globe = "globe",
    HardDrive = "hard-drive",
    Heart = "heart",
    House = "house",
    Info = "info",
    Key = "key",
    List = "list",
    ListChecks = "list-checks",
    MagnifyingGlass = "magnifying-glass",
    MapTrifold = "map-trifold",
    Memory = "memory",
    Microphone = "microphone",
    Minus = "minus",
    Monitor = "monitor",
    Moon = "moon",
    Palette = "palette",
    Pause = "pause",
    PencilSimple = "pencil-simple",
    Play = "play",
    Plus = "plus",
    Prohibit = "prohibit",
    PushPin = "push-pin",
    Robot = "robot",
    SidebarSimple = "sidebar-simple",
    SortAscending = "sort-ascending",
    SortDescending = "sort-descending",
    Spinner = "spinner",
    Square = "square",
    SquaresFour = "squares-four",
    Star = "star",
    Sun = "sun",
    Sword = "sword",
    TerminalWindow = "terminal-window",
    TextAa = "text-aa",
    ThumbsDown = "thumbs-down",
    ThumbsUp = "thumbs-up",
    Trash = "trash",
    Tray = "tray",
    Trophy = "trophy",
    User = "user",
    UserCircle = "user-circle",
    Warning = "warning",
    WarningCircle = "warning-circle",
    WifiSlash = "wifi-slash",
    X = "x",
    XCircle = "x-circle",
}

/// Declares [`Icon`]: each meaning, the glyph that draws it, and what it is for.
macro_rules! icons {
    ($($(#[doc = $doc:literal])* $variant:ident => $glyph:ident,)*) => {
        /// An icon, named by what it means. Draw one with `parts::icon`.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Icon {
            $($(#[doc = $doc])* $variant,)*
        }

        impl Icon {
            /// Every icon, in declaration order (the gallery shows them all).
            pub const ALL: &[Self] = &[$(Self::$variant,)*];

            pub(crate) fn glyph(self) -> Glyph {
                match self {
                    $(Self::$variant => Glyph::$glyph,)*
                }
            }
        }
    };
}

icons! {
    // Places and navigation.
    /// The app's home or start page.
    Home => House,
    /// An overview of several things at once.
    Dashboard => SquaresFour,
    Settings => Gear,
    /// The user's account or profile.
    Account => User,
    /// Colours, theme, density.
    Appearance => Palette,
    /// The app on this computer: window, tray, start-up.
    Desktop => Monitor,
    Menu => List,
    /// The sidebar: its toggle, drawn filled while the sidebar is open.
    Sidebar => SidebarSimple,
    /// More actions than fit: an overflow menu.
    More => DotsThree,
    Back => ArrowLeft,
    Forward => ArrowRight,
    /// The period or page before: the month before in a calendar.
    Previous => CaretLeft,
    /// The period or page after.
    Next => CaretRight,
    /// Opens a row's detail or the next level (a chevron).
    Open => CaretRight,
    /// Opens a collapsed section downwards.
    Expand => CaretDown,
    Collapse => CaretUp,
    /// Leaves the app for a web page.
    ExternalLink => ArrowSquareOut,

    // Finding and arranging.
    Search => MagnifyingGlass,
    Filter => Funnel,
    Sort => ArrowsDownUp,
    SortAscending => SortAscending,
    SortDescending => SortDescending,
    /// Chooses which columns a table shows.
    Columns => Columns,

    // Actions.
    Add => Plus,
    Remove => Minus,
    /// Closes a dialog, a panel or the window.
    Close => X,
    /// Stops work that is running (drawn filled): never the X, so stopping does not
    /// look like hiding.
    Stop => Square,
    Refresh => ArrowsClockwise,
    Edit => PencilSimple,
    /// Back to what it was: a value set by hand returns to the calculation.
    Reset => ArrowCounterClockwise,
    Delete => Trash,
    Copy => Copy,
    Pin => PushPin,
    /// Saves or sends something out of the app.
    Export => Export,
    Undo => ArrowUUpLeft,
    Redo => ArrowUUpRight,
    Show => Eye,
    Hide => EyeSlash,

    // Things.
    Calendar => CalendarBlank,
    Clock => Clock,
    /// An API key or other credential.
    Key => Key,
    /// A value the app worked out rather than read.
    Calculated => Calculator,
    Star => Star,
    Folder => Folder,
    Notifications => Bell,
    /// Light colour scheme.
    Light => Sun,
    /// Dark colour scheme.
    Dark => Moon,

    // Records an app keeps.
    /// A document or record: an order, an invoice, a report.
    Document => FileText,
    /// A company or organisation: a supplier, a business customer.
    Company => Buildings,
    /// A person the app keeps a record of: a customer, a contact.
    Person => UserCircle,
    /// Goods kept in store: stock, inventory, materials.
    Stock => Tray,
    /// Prices, totals and payments.
    Money => Coins,
    /// Tools for developers: simulated failures, debug switches.
    Developer => TerminalWindow,

    // State.
    /// Done, selected, ticked.
    Done => Check,
    /// Finished well: a status icon (use fill).
    Success => CheckCircle,
    Warning => Warning,
    Failed => XCircle,
    Info => Info,
    /// No connection to the service.
    Offline => WifiSlash,
    /// An action is running (`parts::Spinner` turns it).
    Loading => CircleNotch,

    // Window controls.
    Minimize => Minus,
    Maximize => Square,
    /// Restores a maximized window.
    Restore => CopySimple,
}

impl Icon {
    /// The asset path of this icon in `weight`, served by [`Assets`].
    pub fn path(self, weight: IconWeight) -> SharedString {
        self.glyph().path(weight).into()
    }

    /// The Phosphor glyph that draws it (its name in `assets/phosphor/glyphs.txt`).
    pub fn glyph_name(self) -> &'static str {
        self.glyph().name()
    }
}

/// The Lucide icons served as Phosphor: gpui-component's own icons (its default
/// bundle) and those apps name through `gpui::assets::IconName`. A Lucide icon not
/// listed here is served from the Lucide set.
const LUCIDE: &[(&str, Glyph, IconWeight)] = &[
    ("a-large-small", Glyph::TextAa, IconWeight::Regular),
    ("arrow-down", Glyph::ArrowDown, IconWeight::Regular),
    ("arrow-left", Glyph::ArrowLeft, IconWeight::Regular),
    ("arrow-right", Glyph::ArrowRight, IconWeight::Regular),
    ("arrow-up", Glyph::ArrowUp, IconWeight::Regular),
    ("arrow-up-down", Glyph::ArrowsDownUp, IconWeight::Regular),
    ("asterisk", Glyph::Asterisk, IconWeight::Regular),
    ("ban", Glyph::Prohibit, IconWeight::Regular),
    ("bell", Glyph::Bell, IconWeight::Regular),
    ("book-open", Glyph::BookOpen, IconWeight::Regular),
    ("bot", Glyph::Robot, IconWeight::Regular),
    ("building-2", Glyph::Buildings, IconWeight::Regular),
    ("calculator", Glyph::Calculator, IconWeight::Regular),
    ("calendar", Glyph::CalendarBlank, IconWeight::Regular),
    ("chart-pie", Glyph::ChartPie, IconWeight::Regular),
    ("check", Glyph::Check, IconWeight::Regular),
    ("chevron-down", Glyph::CaretDown, IconWeight::Regular),
    ("chevron-left", Glyph::CaretLeft, IconWeight::Regular),
    ("chevron-right", Glyph::CaretRight, IconWeight::Regular),
    ("chevron-up", Glyph::CaretUp, IconWeight::Regular),
    ("chevrons-up-down", Glyph::CaretUpDown, IconWeight::Regular),
    ("circle-alert", Glyph::WarningCircle, IconWeight::Regular),
    ("circle-check", Glyph::CheckCircle, IconWeight::Regular),
    ("circle-user", Glyph::UserCircle, IconWeight::Regular),
    ("circle-x", Glyph::XCircle, IconWeight::Regular),
    ("clock", Glyph::Clock, IconWeight::Regular),
    ("close", Glyph::X, IconWeight::Regular),
    ("coins", Glyph::Coins, IconWeight::Regular),
    ("copy", Glyph::Copy, IconWeight::Regular),
    ("cpu", Glyph::Cpu, IconWeight::Regular),
    ("dash", Glyph::Minus, IconWeight::Regular),
    ("delete", Glyph::Backspace, IconWeight::Regular),
    ("ellipsis", Glyph::DotsThree, IconWeight::Regular),
    (
        "ellipsis-vertical",
        Glyph::DotsThreeVertical,
        IconWeight::Regular,
    ),
    ("external-link", Glyph::ArrowSquareOut, IconWeight::Regular),
    ("eye", Glyph::Eye, IconWeight::Regular),
    ("eye-off", Glyph::EyeSlash, IconWeight::Regular),
    ("file", Glyph::File, IconWeight::Regular),
    ("file-text", Glyph::FileText, IconWeight::Regular),
    ("folder", Glyph::Folder, IconWeight::Regular),
    ("folder-closed", Glyph::Folder, IconWeight::Regular),
    ("folder-open", Glyph::FolderOpen, IconWeight::Regular),
    ("funnel", Glyph::Funnel, IconWeight::Regular),
    ("github", Glyph::GithubLogo, IconWeight::Regular),
    ("globe", Glyph::Globe, IconWeight::Regular),
    ("hard-drive", Glyph::HardDrive, IconWeight::Regular),
    ("heart", Glyph::Heart, IconWeight::Regular),
    ("house", Glyph::House, IconWeight::Regular),
    ("inbox", Glyph::Tray, IconWeight::Regular),
    ("info", Glyph::Info, IconWeight::Regular),
    ("key", Glyph::Key, IconWeight::Regular),
    ("key-round", Glyph::Key, IconWeight::Regular),
    ("layout-dashboard", Glyph::SquaresFour, IconWeight::Regular),
    ("layout-grid", Glyph::SquaresFour, IconWeight::Regular),
    ("list-checks", Glyph::ListChecks, IconWeight::Regular),
    ("loader", Glyph::Spinner, IconWeight::Regular),
    ("loader-circle", Glyph::CircleNotch, IconWeight::Regular),
    ("map", Glyph::MapTrifold, IconWeight::Regular),
    ("maximize", Glyph::CornersOut, IconWeight::Regular),
    ("memory-stick", Glyph::Memory, IconWeight::Regular),
    ("menu", Glyph::List, IconWeight::Regular),
    ("mic", Glyph::Microphone, IconWeight::Regular),
    ("minimize", Glyph::CornersIn, IconWeight::Regular),
    ("minus", Glyph::Minus, IconWeight::Regular),
    ("monitor", Glyph::Monitor, IconWeight::Regular),
    ("moon", Glyph::Moon, IconWeight::Regular),
    ("palette", Glyph::Palette, IconWeight::Regular),
    ("pause", Glyph::Pause, IconWeight::Regular),
    ("pencil", Glyph::PencilSimple, IconWeight::Regular),
    ("pin", Glyph::PushPin, IconWeight::Regular),
    ("play", Glyph::Play, IconWeight::Regular),
    ("plus", Glyph::Plus, IconWeight::Regular),
    ("redo", Glyph::ArrowClockwise, IconWeight::Regular),
    ("redo-2", Glyph::ArrowUUpRight, IconWeight::Regular),
    ("refresh-cw", Glyph::ArrowsClockwise, IconWeight::Regular),
    ("rotate-cw", Glyph::ArrowClockwise, IconWeight::Regular),
    ("search", Glyph::MagnifyingGlass, IconWeight::Regular),
    ("settings", Glyph::Gear, IconWeight::Regular),
    ("settings-2", Glyph::GearSix, IconWeight::Regular),
    ("sort-ascending", Glyph::SortAscending, IconWeight::Regular),
    (
        "sort-descending",
        Glyph::SortDescending,
        IconWeight::Regular,
    ),
    ("square", Glyph::Square, IconWeight::Regular),
    (
        "square-terminal",
        Glyph::TerminalWindow,
        IconWeight::Regular,
    ),
    ("star", Glyph::Star, IconWeight::Regular),
    ("star-fill", Glyph::Star, IconWeight::Fill),
    ("sun", Glyph::Sun, IconWeight::Regular),
    ("sword", Glyph::Sword, IconWeight::Regular),
    ("thumbs-down", Glyph::ThumbsDown, IconWeight::Regular),
    ("thumbs-up", Glyph::ThumbsUp, IconWeight::Regular),
    ("trash", Glyph::Trash, IconWeight::Regular),
    ("triangle-alert", Glyph::Warning, IconWeight::Regular),
    ("trophy", Glyph::Trophy, IconWeight::Regular),
    ("undo", Glyph::ArrowCounterClockwise, IconWeight::Regular),
    ("undo-2", Glyph::ArrowUUpLeft, IconWeight::Regular),
    ("user", Glyph::User, IconWeight::Regular),
    ("wifi-off", Glyph::WifiSlash, IconWeight::Regular),
    ("window-close", Glyph::X, IconWeight::Regular),
    ("window-maximize", Glyph::Square, IconWeight::Regular),
    ("window-minimize", Glyph::Minus, IconWeight::Regular),
    ("window-restore", Glyph::CopySimple, IconWeight::Regular),
    ("x", Glyph::X, IconWeight::Regular),
];

/// The Phosphor glyph a Lucide asset path is served as, if it has one.
fn lucide_glyph(path: &str) -> Option<(Glyph, IconWeight)> {
    let stem = path.strip_prefix("icons/")?.strip_suffix(".svg")?;
    LUCIDE
        .iter()
        .find(|(lucide, ..)| *lucide == stem)
        .map(|&(_, glyph, weight)| (glyph, weight))
}

/// The Phosphor path a Lucide icon is drawn from in `weight`, if it has an equivalent.
/// Its regular weight is what [`Assets`] serves under the Lucide path anyway; this
/// gives the fill twin too (a selected nav item named by `IconName`).
pub(crate) fn lucide_as_phosphor(name: IconName, weight: IconWeight) -> Option<&'static str> {
    let (glyph, mapped) = lucide_glyph(&name.path())?;
    // A Lucide icon that is itself a fill (`star-fill`) stays one.
    let weight = if mapped == IconWeight::Fill {
        mapped
    } else {
        weight
    };
    Some(glyph.path(weight))
}

/// The kit's assets: the bundled Phosphor glyphs, also under the Lucide paths
/// gpui-component asks for, and the complete Lucide set for every other icon.
/// [`crate::application`] registers it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Assets;

impl Assets {
    fn phosphor(path: &str) -> Option<&'static [u8]> {
        if !path.starts_with("phosphor/") {
            return None;
        }
        Glyph::ALL.iter().find_map(|glyph| {
            [IconWeight::Regular, IconWeight::Fill]
                .into_iter()
                .find(|&weight| glyph.path(weight) == path)
                .map(|weight| glyph.svg(weight))
        })
    }
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some(svg) = Self::phosphor(path) {
            return Ok(Some(Cow::Borrowed(svg)));
        }
        if let Some((glyph, weight)) = lucide_glyph(path) {
            return Ok(Some(Cow::Borrowed(glyph.svg(weight))));
        }
        AllAssets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths: Vec<SharedString> = Glyph::ALL
            .iter()
            .flat_map(|glyph| [IconWeight::Regular, IconWeight::Fill].map(|w| glyph.path(w)))
            .filter(|p| p.starts_with(path))
            .map(SharedString::from)
            .collect();
        paths.extend(AllAssets.list(path)?);
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::*;

    fn asset_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/phosphor")
    }

    fn file_names(dir: &str) -> BTreeSet<String> {
        std::fs::read_dir(asset_dir().join(dir))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect()
    }

    /// `glyphs.txt` (what fetch.sh fetches), the files and the code name the same set.
    #[test]
    fn glyph_list_files_and_code_agree() {
        let listed = std::fs::read_to_string(asset_dir().join("glyphs.txt")).unwrap();
        let listed: Vec<&str> = listed.lines().filter(|l| !l.is_empty()).collect();
        let coded: Vec<&str> = Glyph::ALL.iter().map(|g| g.name()).collect();
        assert_eq!(
            listed, coded,
            "glyphs.txt and the glyphs! list differ (keep both sorted)"
        );
        let regular: BTreeSet<String> = coded.iter().map(|n| format!("{n}.svg")).collect();
        let fill: BTreeSet<String> = coded.iter().map(|n| format!("{n}-fill.svg")).collect();
        assert_eq!(file_names("regular"), regular);
        assert_eq!(file_names("fill"), fill);
        assert!(asset_dir().join("LICENSE").exists());
    }

    /// No glyph is bundled that nothing draws.
    #[test]
    fn every_glyph_is_used() {
        let used: BTreeSet<&str> = Icon::ALL
            .iter()
            .map(|i| i.glyph())
            .chain(LUCIDE.iter().map(|(_, g, _)| *g))
            .map(Glyph::name)
            .collect();
        let unused: Vec<&str> = Glyph::ALL
            .iter()
            .map(|g| g.name())
            .filter(|n| !used.contains(n))
            .collect();
        assert!(unused.is_empty(), "unused glyphs: {unused:?}");
    }

    #[test]
    fn every_icon_loads_in_both_weights() {
        for icon in Icon::ALL {
            for weight in [IconWeight::Regular, IconWeight::Fill] {
                let svg = Assets.load(&icon.path(weight)).unwrap().unwrap();
                assert!(svg.starts_with(b"<svg"), "{icon:?} {weight:?}");
            }
        }
    }

    /// Every mapped Lucide name exists in the Lucide set (a typo would never be asked
    /// for) and is served as its Phosphor glyph.
    #[test]
    fn lucide_paths_are_served_as_phosphor() {
        let mut seen = BTreeSet::new();
        for (lucide, glyph, weight) in LUCIDE {
            assert!(seen.insert(*lucide), "{lucide} mapped twice");
            let path = format!("icons/{lucide}.svg");
            assert!(AllAssets.load(&path).is_ok(), "no Lucide icon {lucide}");
            let served = Assets.load(&path).unwrap().unwrap();
            assert_eq!(&*served, glyph.svg(*weight), "{lucide}");
        }
    }

    #[test]
    fn unmapped_lucide_icons_fall_back() {
        let path = IconName::PanelLeft.path();
        let served = Assets.load(&path).unwrap().unwrap();
        assert_eq!(served, AllAssets.load(&path).unwrap().unwrap());
        assert!(Assets.load("icons/no-such-icon.svg").is_err());
    }

    #[test]
    fn lucide_names_get_a_fill_twin() {
        assert_eq!(
            lucide_as_phosphor(IconName::House, IconWeight::Fill),
            Some("phosphor/fill/house-fill.svg")
        );
        assert_eq!(
            lucide_as_phosphor(IconName::StarFill, IconWeight::Regular),
            Some("phosphor/fill/star-fill.svg")
        );
        assert_eq!(
            lucide_as_phosphor(IconName::PanelLeft, IconWeight::Fill),
            None
        );
    }

    #[test]
    fn sizes_follow_density() {
        assert_eq!(IconSize::Text.px(Density::Comfortable), px(16.));
        assert_eq!(IconSize::Control.px(Density::Comfortable), px(20.));
        assert_eq!(IconSize::Control.px(Density::Compact), px(16.));
        assert_eq!(IconSize::from(px(24.)).px(Density::Compact), px(24.));
    }
}
