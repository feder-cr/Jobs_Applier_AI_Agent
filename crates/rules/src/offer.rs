//! What AIHawk offers and what it costs. The numbers live here and nowhere else.

use contract::{Pack, PackSize};

/// What everyone starts with.
pub const FREE_APPLICATIONS: i64 = 25;
/// Of one application.
pub const PRICE_CENTS: i64 = 6;
/// The date of the terms people accept today. Stored with each person who does.
pub const TERMS_VERSION: &str = "2026-12-28";

pub fn packs() -> Vec<Pack> {
    let sizes = PackSize::ALL.into_iter().map(PackSize::applications);
    let packs = sizes.map(|applications| Pack {
        applications,
        amount_cents: applications * PRICE_CENTS,
    });
    packs.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pack_costs_as_much_as_its_applications() {
        let costs: Vec<_> = packs()
            .iter()
            .map(|pack| (pack.applications, pack.amount_cents))
            .collect();
        assert_eq!(costs, [(100, 600), (250, 1500), (1000, 6000)]);
    }
}
