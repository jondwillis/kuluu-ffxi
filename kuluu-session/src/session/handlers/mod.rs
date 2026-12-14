//! Server-to-client packet handlers, one module per packet domain.
//!
//! Each domain lists the opcodes it owns. [`dispatch`] finds the one domain for an opcode, and a
//! test rejects an opcode that two domains claim.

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
