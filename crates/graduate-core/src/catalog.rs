//! The production catalog graduate ships: what every product answers
//! before it ships, whatever its demo did. Compiled in, so one release of
//! graduate holds one version of it; `graduate help catalog` says how an
//! entry is added and the version raised.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

/// The catalog's version: the `since` of its newest entries. Raised by one
/// whenever entries are added.
pub const VERSION: u32 = 1;

/// A field of production work an entry belongs to: the part of its id
/// before `/`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Domain {
    Account,
    Payment,
    Operations,
    Infrastructure,
    Quality,
    Compliance,
}

impl Domain {
    /// Every domain, in the order the catalog lists them.
    pub const ALL: [Domain; 6] = [
        Domain::Account,
        Domain::Payment,
        Domain::Operations,
        Domain::Infrastructure,
        Domain::Quality,
        Domain::Compliance,
    ];

    /// Its name, as an entry's id and the JSON write it.
    pub fn name(self) -> &'static str {
        match self {
            Domain::Account => "account",
            Domain::Payment => "payment",
            Domain::Operations => "operations",
            Domain::Infrastructure => "infrastructure",
            Domain::Quality => "quality",
            Domain::Compliance => "compliance",
        }
    }
}

/// One thing a product needs to ship: its id `<domain>/<name>`, what it is,
/// why the product needs it, and how it counts as done.
/// Its text is borrowed from the binary, or owned where a client read it
/// from an answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: Cow<'static, str>,
    pub domain: Domain,
    pub title: Cow<'static, str>,
    pub why: Cow<'static, str>,
    pub done: Cow<'static, str>,
    /// The catalog version that added it: a product that answered an older
    /// version has not answered it yet.
    pub since: u32,
}

/// Writes `ENTRIES` from each domain's entries, in order: an id is its
/// domain's name, `/`, then the entry's own name.
macro_rules! catalog {
    ($($domain:ident $prefix:literal {
        $($name:literal: $title:literal, $why:literal, $done:literal, since $since:literal;)*
    })*) => {
        /// The catalog, grouped by domain in `Domain::ALL`'s order. An entry
        /// is never removed or renamed: products' answers name it by its id.
        pub static ENTRIES: &[Entry] = &[$($(Entry {
            id: Cow::Borrowed(concat!($prefix, "/", $name)),
            domain: Domain::$domain,
            title: Cow::Borrowed($title),
            why: Cow::Borrowed($why),
            done: Cow::Borrowed($done),
            since: $since,
        },)*)*];
    };
}

catalog! {
    Account "account" {
        "email":
            "Email sign-in",
            "The sign-in every market accepts, and the one a user recovers an account with.",
            "A user signs up, verifies the address, signs out, signs in, and resets a forgotten password, on the product, by a flow `trot-cli replay` answers green.",
            since 1;
        "apple":
            "Sign in with Apple",
            "App Store review requires it of an iOS app that offers another third-party sign-in.",
            "A user signs in with Apple on a device, including with a hidden relay address, and the server verifies Apple's identity token.",
            since 1;
        "google":
            "Google sign-in",
            "The sign-in most users outside China expect.",
            "A user signs in with Google, and the server verifies Google's ID token against the product's client id.",
            since 1;
        "wechat":
            "WeChat sign-in",
            "The sign-in users in China expect.",
            "A user of the China build signs in with WeChat, and the server exchanges the code for the user's openid and unionid.",
            since 1;
        "phone":
            "Phone-number sign-in",
            "China requires a real-name phone number for an account that posts or pays, and its users sign in by SMS code.",
            "A user signs in by an SMS code, sent through a provider with a per-number and per-device send limit.",
            since 1;
        "delete-and-export":
            "Account deletion and data export",
            "App Store review requires deletion in the app; GDPR and PIPL give the user their data.",
            "A user deletes the account from inside the app and the server erases or anonymises their records; a user asks for their data and receives it in a readable file.",
            since 1;
    }
    Payment "payment" {
        "paywall":
            "Paywall",
            "The product earns through it: what is free, what is paid, and the screen that sells it.",
            "A free user reaches the paywall where the product decides, buys with a sandbox account, and gets the paid features at once.",
            since 1;
        "entitlements":
            "Server-side entitlements",
            "What a user paid for is decided on the server from verified receipts, never trusted from the app.",
            "The server verifies each purchase with the store (App Store Server API, or the China channel's), keeps the entitlement, follows renewals and refunds by the store's notifications, and every paid endpoint checks it.",
            since 1;
        "restore":
            "Restore purchases",
            "App Store review requires it, and a user on a new device expects what they paid for.",
            "A user who bought on one device restores on another, signed in or not, and gets the same entitlement.",
            since 1;
    }
    Operations "operations" {
        "analytics":
            "Analytics events",
            "Without events nobody knows which screens are used, where users drop off, or whether a change helped.",
            "A written event plan names each event and its properties; the product sends them, they arrive in the analytics tool, and a funnel of the main flow can be drawn from them.",
            since 1;
        "admin":
            "Operations console",
            "Operators look up a user, fix an account, grant a refund or change content without a developer.",
            "An operator, signed in with a role, finds a user, sees their entitlements and recent activity, and does the product's support actions, each one logged with who did it.",
            since 1;
        "support":
            "Support entry",
            "A user who is stuck reaches a person from inside the app, and app review asks for a support contact.",
            "The app has a way to reach support that carries the user's id, app version and device, and someone answers it.",
            since 1;
        "push":
            "Push notifications",
            "The product reaches users who are not in the app: reminders, replies, renewals.",
            "The app asks permission at a moment it explains, the server keeps device tokens, and a notification sent from the server arrives on a device (APNs, and the China channel's where it ships there).",
            since 1;
    }
    Infrastructure "infrastructure" {
        "scale-out":
            "Horizontal scale-out",
            "One server cannot hold the load or survive its own restart; the service runs as several identical instances.",
            "The service keeps no state in its process (sessions, uploads and jobs live in shared storage: a database, an object store, a queue), and two instances behind a load balancer pass the same flows as one.",
            since 1;
        "monitoring":
            "Monitoring and alerts",
            "An outage is learned of from an alert, not from users.",
            "Health, error rate and latency of each service are measured, and an alert on each reaches a person on call; one has been fired on purpose and seen.",
            since 1;
        "logs":
            "Logs",
            "A problem a user reports is found again from what the service wrote.",
            "Every service writes structured logs with a request id to one place kept for a stated time, searchable by user id, and with no secret or personal data beyond what the privacy policy names.",
            since 1;
        "backup":
            "Backup and restore",
            "A lost database is a lost product unless it is backed up and the restore has been done once.",
            "Each store of user data is backed up on a schedule to another place, and a restore to a fresh environment has been run and timed.",
            since 1;
        "rate-limits":
            "Rate limits and quotas",
            "One user, a bot or a bug can otherwise spend the product's money (model calls, SMS) or take the service down.",
            "Each public endpoint has a limit per user and per address, each costly call a quota per user or plan, and a request past either is refused with a clear error.",
            since 1;
        "regions":
            "Multi-region deployment",
            "Users in China and outside it are served from where their data may live and where the network reaches them.",
            "Each market's deployment runs in its own region with its own data, the app reaches the right one, and the domestic deployment does not depend on a service blocked there.",
            since 1;
    }
    Quality "quality" {
        "render-matrix":
            "Rendering test matrix",
            "A screen that looks right on one device breaks on another size, language, text size or dark mode.",
            "Each screen is captured across the stated devices, languages, dynamic-type sizes and light and dark, and compared to approved images in CI.",
            since 1;
        "flow-regression":
            "Flow regression (trot-cli)",
            "A change that breaks a main flow is caught before it ships.",
            "Each main flow has a trot-cli flow that walks it on the product, and `trot-cli replay` answers them all green before every release.",
            since 1;
        "crash-reports":
            "Crash reporting",
            "A crash on a user's device is otherwise never seen.",
            "The app and the server send crashes, with symbols, to one tool; a crash caused on purpose has been seen there with its stack.",
            since 1;
    }
    Compliance "compliance" {
        "privacy-policy":
            "Privacy policy",
            "Both app stores and the law require one that says truly what is collected and why.",
            "A privacy policy for each market is published at a stable URL, linked from the app and the store listing, and names every kind of data the product and its SDKs collect.",
            since 1;
        "privacy-manifest":
            "Privacy manifest (PrivacyInfo)",
            "App Store Connect refuses an app whose PrivacyInfo.xcprivacy lacks a required reason API or tracking domain.",
            "The app and each SDK in it ship a PrivacyInfo.xcprivacy, and the App Store privacy labels agree with it and the privacy policy.",
            since 1;
        "app-review":
            "App Store review materials",
            "Review rejects an app it cannot sign into or whose listing it cannot check.",
            "A review account with sample data, review notes for each non-obvious feature, screenshots, description, age rating and support URL are ready in App Store Connect.",
            since 1;
        "icp":
            "ICP filing (China)",
            "A website or app served in mainland China needs an ICP filing, and app stores there ask for its number.",
            "The domains and the app of the China build have an ICP filing number, shown where the rules require it.",
            since 1;
        "genai-filing":
            "Generative-AI filing (China)",
            "A generative-AI service offered to the public in China must be filed, or use a filed model and register its use.",
            "The China build uses only filed models, and the product's own filing or registration is approved and its number shown where required.",
            since 1;
        "terms":
            "Terms of service",
            "Paid features and user content need terms the user accepts.",
            "Terms for each market are published at a stable URL, the user accepts them at sign-up, and the paywall links them.",
            since 1;
        "age-and-content":
            "Age rating and content safety",
            "A product that shows generated or user content answers for what it shows, and stores rate it by age.",
            "The store age rating is answered truly, generated and user content passes a filter on the server, and a user can report content.",
            since 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_id_is_unique() {
        let mut ids: Vec<_> = ENTRIES.iter().map(|e| &e.id).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), before, "an id is written twice");
    }

    #[test]
    fn every_id_is_its_domain_then_a_lowercase_name() {
        for entry in ENTRIES {
            let (domain, name) = entry.id.split_once('/').expect(&entry.id);
            assert_eq!(domain, entry.domain.name(), "{}", entry.id);
            let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
            assert!(
                !name.is_empty() && name.bytes().all(plain),
                "{}: the name is lowercase letters, digits and `-`",
                entry.id
            );
        }
    }

    #[test]
    fn the_entries_are_grouped_by_domain_in_order() {
        let order = |d: Domain| Domain::ALL.iter().position(|&a| a == d).unwrap();
        for pair in ENTRIES.windows(2) {
            assert!(
                order(pair[0].domain) <= order(pair[1].domain),
                "{} comes before {}",
                pair[0].id,
                pair[1].id
            );
        }
    }

    #[test]
    fn every_domain_has_an_entry() {
        for domain in Domain::ALL {
            assert!(ENTRIES.iter().any(|e| e.domain == domain), "{domain:?}");
        }
    }

    #[test]
    fn every_entry_says_why_and_how_it_is_done() {
        for entry in ENTRIES {
            assert!(
                [&entry.title, &entry.why, &entry.done]
                    .iter()
                    .all(|t| !t.trim().is_empty()),
                "{}",
                entry.id
            );
        }
    }

    #[test]
    fn the_version_is_the_newest_entrys() {
        assert!(ENTRIES.iter().all(|e| (1..=VERSION).contains(&e.since)));
        assert!(ENTRIES.iter().any(|e| e.since == VERSION));
    }

    #[test]
    fn version_1_holds_what_the_owner_listed() {
        for id in [
            "account/email",
            "account/apple",
            "account/google",
            "account/wechat",
            "account/phone",
            "account/delete-and-export",
            "payment/paywall",
            "payment/entitlements",
            "payment/restore",
            "operations/analytics",
            "operations/admin",
            "operations/support",
            "operations/push",
            "infrastructure/scale-out",
            "infrastructure/monitoring",
            "infrastructure/logs",
            "infrastructure/backup",
            "infrastructure/rate-limits",
            "infrastructure/regions",
            "quality/render-matrix",
            "quality/flow-regression",
            "quality/crash-reports",
            "compliance/privacy-policy",
            "compliance/privacy-manifest",
            "compliance/app-review",
            "compliance/icp",
            "compliance/genai-filing",
        ] {
            assert!(ENTRIES.iter().any(|e| e.id == id && e.since == 1), "{id}");
        }
    }
}
