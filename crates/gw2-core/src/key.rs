//! The API key: what it grants, and whether that is enough for the app.

use gw2_api::endpoints::tokeninfo::SubtokenPermission;

/// Permissions the app reads with, in the order the settings hint lists them.
pub const WANTED: [SubtokenPermission; 7] = [
    SubtokenPermission::Account,
    SubtokenPermission::Characters,
    SubtokenPermission::Inventories,
    SubtokenPermission::Progression,
    SubtokenPermission::Tradingpost,
    SubtokenPermission::Unlocks,
    SubtokenPermission::Wallet,
];

/// The outcome of checking a key against the API.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyCheck {
    /// The account the key belongs to, e.g. `Name.1234`.
    pub account: String,
    /// The name the owner gave the key.
    pub key_name: String,
    /// Wanted permissions the key lacks; the app works with less but shows less.
    pub missing: Vec<SubtokenPermission>,
}

/// Which of [`WANTED`] are not in `granted`.
pub fn missing(granted: &[SubtokenPermission]) -> Vec<SubtokenPermission> {
    WANTED
        .iter()
        .filter(|p| !granted.contains(p))
        .cloned()
        .collect()
}

/// The permission as the API spells it (`wallet`, `tradingpost`).
pub fn permission_name(permission: &SubtokenPermission) -> String {
    format!("{permission:?}").to_lowercase()
}

/// A key as the user may paste it: trimmed; the API's format is two GUIDs.
pub fn normalise(key: &str) -> Option<String> {
    let key = key.trim();
    let plausible = key.len() >= 32 && key.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
    plausible.then(|| key.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_lists_only_wanted_permissions_in_order() {
        let granted = [
            SubtokenPermission::Account,
            SubtokenPermission::Wallet,
            SubtokenPermission::Guilds,
        ];
        let names: Vec<String> = missing(&granted).iter().map(permission_name).collect();
        assert_eq!(
            names,
            [
                "characters",
                "inventories",
                "progression",
                "tradingpost",
                "unlocks"
            ]
        );
    }

    #[test]
    fn normalise_trims_and_rejects_junk() {
        let key = "ABCDEF01-2345-6789-ABCD-EF0123456789ABCDEF01-2345-6789-ABCD-EF0123456789";
        assert_eq!(normalise(&format!("  {key}\n")).as_deref(), Some(key));
        assert_eq!(normalise("not a key"), None);
        assert_eq!(normalise(""), None);
    }
}
