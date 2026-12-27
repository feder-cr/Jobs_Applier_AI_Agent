use contract::{Dollars, Offer};
use rules::offer::{FREE_APPLICATIONS, PRICE_CENTS, TERMS_VERSION, packs};

use crate::Server;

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
