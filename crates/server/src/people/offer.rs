//! What AIHawk offers and what it costs. The numbers live here and nowhere else.

use contract::{Dollars, Offer, Pack, PackSize};

use crate::Server;

pub const FREE_APPLICATIONS: i64 = 25;
pub const PRICE_CENTS: i64 = 6;
/// The date of the terms people accept today. Stored with each person who does.
pub const TERMS_VERSION: &str = "2026-12-27";

pub(super) fn packs() -> Vec<Pack> {
    let pack = |size: PackSize| Pack {
        applications: size.applications(),
        amount_cents: size.applications() * PRICE_CENTS,
    };
    PackSize::ALL.map(pack).into()
}

pub fn read_offer(server: &Server) -> Offer {
    let page = |path| {
        let url = server.settings.site_url.join(path);
        url.expect("a path of ours fits any web address").into()
    };
    Offer {
        free_applications: FREE_APPLICATIONS,
        price_cents: PRICE_CENTS,
        currency: Dollars::Usd,
        packs: packs(),
        packs_on_sale: server.settings.payments.on_sale(),
        terms_version: TERMS_VERSION.into(),
        terms_url: page("/terms"),
        privacy_url: page("/privacy"),
    }
}
