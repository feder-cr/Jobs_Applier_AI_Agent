use contract::Account;

use super::offer::{PRICE_CENTS, packs};
use super::{Person, read_profile};
use crate::{Result, Server, money};

pub async fn read_account(server: &Server, person: &Person) -> Result<Account> {
    let left = async { Ok(money::read_left(&server.db, person.id).await?) };
    let has_bought = async {
        let bought = "SELECT EXISTS (SELECT 1 FROM purchases WHERE person_id = $1 AND status <> 'pending')";
        Ok(sqlx::query_scalar(bought).bind(person.id).fetch_one(&server.db).await?)
    };
    let (applications_left, profile, has_bought) = tokio::try_join!(left, read_profile(server, person), has_bought)?;
    Ok(Account {
        email: person.email.clone(),
        applications_left,
        has_bought,
        price_cents: PRICE_CENTS,
        packs: packs(),
        packs_on_sale: server.settings.payments.on_sale(),
        ready: profile.ready,
    })
}
