//! Server-to-client packet handlers, one module per packet domain.
//!
//! Each domain lists the opcodes it owns. [`dispatch`] finds the one domain for an opcode, and
//! tests reject an opcode that two domains claim and a match arm that the list lacks.

use super::*;

mod char_update;
mod chat;
mod combat;
mod entity;
mod event;
mod inventory;
mod login;
mod party;
mod shop;
mod status;
mod trade;
mod zone;

type DomainHandler = fn(
    &framing::SubPacket<'_>,
    &mut MapConnectionContext,
    &ffxi_dat::autotranslate_names::InstalledNames,
    &mut ChatReceiptScope,
) -> bool;

const DOMAINS: &[(&[u16], DomainHandler)] = &[
    (zone::OPCODES, zone::handle),
    (login::OPCODES, login::handle),
    (char_update::OPCODES, char_update::handle),
    (entity::OPCODES, entity::handle),
    (combat::OPCODES, combat::handle),
    (shop::OPCODES, shop::handle),
    (trade::OPCODES, trade::handle),
    (inventory::OPCODES, inventory::handle),
    (chat::OPCODES, chat::handle),
    (party::OPCODES, party::handle),
    (event::OPCODES, event::handle),
    (status::OPCODES, status::handle),
];

/// Runs the handler of the domain that owns the opcode. Returns false when no domain owns it.
pub(super) fn dispatch(
    sub: &framing::SubPacket<'_>,
    ctx: &mut MapConnectionContext,
    autotranslate_names: &ffxi_dat::autotranslate_names::InstalledNames,
    chat_receipts: &mut ChatReceiptScope,
) -> bool {
    DOMAINS
        .iter()
        .find(|(opcodes, _)| opcodes.contains(&sub.opcode))
        .is_some_and(|(_, handle)| handle(sub, ctx, autotranslate_names, chat_receipts))
}

#[cfg(test)]
mod tests {
    use super::DOMAINS;
    use std::collections::BTreeSet;

    const SOURCES: &[(&str, &str)] = &[
        ("zone.rs", include_str!("zone.rs")),
        ("login.rs", include_str!("login.rs")),
        ("char_update.rs", include_str!("char_update.rs")),
        ("entity.rs", include_str!("entity.rs")),
        ("combat.rs", include_str!("combat.rs")),
        ("shop.rs", include_str!("shop.rs")),
        ("trade.rs", include_str!("trade.rs")),
        ("inventory.rs", include_str!("inventory.rs")),
        ("chat.rs", include_str!("chat.rs")),
        ("party.rs", include_str!("party.rs")),
        ("event.rs", include_str!("event.rs")),
        ("status.rs", include_str!("status.rs")),
    ];

    /// The names in the module's `OPCODES` list, as written.
    fn listed(source: &str) -> BTreeSet<String> {
        let (_, rest) = source
            .split_once("const OPCODES: &[u16] = &[")
            .expect("an OPCODES list");
        let (list, _) = rest.split_once("];").expect("the end of the list");
        list.split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// The opcode patterns of the module's `match sub.opcode` arms, as written. Reads the
    /// rustfmt layout: each arm pattern starts one level inside the match.
    fn matched(source: &str) -> BTreeSet<String> {
        let (before, body) = source
            .split_once("match sub.opcode {\n")
            .expect("a match on the opcode");
        let opening = before.rsplit('\n').next().unwrap_or_default();
        let arm_depth = opening.len() - opening.trim_start().len() + 4;
        let mut found = BTreeSet::new();
        let mut pattern = String::new();
        for line in body.lines() {
            let text = line.trim_start();
            let depth = line.len() - text.len();
            if text.is_empty() {
                continue;
            }
            if depth < arm_depth {
                break;
            }
            if depth > arm_depth || text.starts_with(['}', ')', ']', '/', '#']) {
                continue;
            }
            pattern.push_str(text);
            let Some((head, _)) = pattern.split_once("=>") else {
                continue;
            };
            let head = head.split(" if ").next().unwrap_or_default();
            let head = head.split_once('@').map_or(head, |(_, bound)| bound);
            found.extend(
                head.split('|')
                    .map(|name| name.trim_matches([' ', '(', ')']))
                    .filter(|name| !name.is_empty() && *name != "_")
                    .map(str::to_owned),
            );
            pattern.clear();
        }
        found
    }

    /// An arm that the list lacks never receives its packets, because [`super::dispatch`]
    /// routes by the list.
    #[test]
    fn each_domain_lists_exactly_the_opcodes_it_matches() {
        assert_eq!(SOURCES.len(), DOMAINS.len(), "name each domain's source");
        for (name, source) in SOURCES {
            assert_eq!(matched(source), listed(source), "{name}");
        }
    }

    #[test]
    fn no_opcode_is_registered_by_two_domains() {
        let mut seen = std::collections::HashMap::new();
        for (index, (opcodes, _)) in DOMAINS.iter().enumerate() {
            for opcode in *opcodes {
                if let Some(first) = seen.insert(*opcode, index) {
                    panic!("opcode {opcode:#05x} is in domains {first} and {index}");
                }
            }
        }
    }
}
