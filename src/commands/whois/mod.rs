use std::num::NonZeroU64;
use std::sync::Arc;

use fluxer_builders::MessagePayload;
use fluxer_core::structures::Message;
use wikiauthbot_db::WhoisResult;

use crate::{BotState, Result};

mod fetch;
mod updates;
pub use fetch::fetch_whois;
pub(crate) use updates::{check_blocks, update_roles};

pub async fn whois_cmd(
    state: &Arc<BotState>,
    message: &Message,
    user_id: u64,
    guild_id: u64,
) -> Result {
    let db = state.db.in_guild(NonZeroU64::new(guild_id).unwrap());

    if !db.has_server_settings() {
        let payload = MessagePayload::new()
            .content("This server has not been setup. Please contact the server owner for setup assistance.")
            .build();
        let _ = message.send(&state.rest, &payload).await;
        return Ok(());
    }

    let whois = db.whois(user_id).await?;

    let Some(WhoisResult { wikimedia_id }) = whois else {
        let msg_text = db.get_message("whois_no_user_found")?;
        let payload = MessagePayload::new().content(&*msg_text).build();
        let _ = message.send(&state.rest, &payload).await;
        return Ok(());
    };

    let whois = fetch_whois(&state.mwclient, wikimedia_id).await?;
    let whois = whois.into_embeddable(user_id).await?;

    // Check blocks and update roles if the user is a member
    if check_blocks(&state.rest, &db, user_id, &whois)
        .await?
        .is_continue()
    {
        update_roles(&state.rest, &db, user_id, &whois).await?;
    }

    let embed = whois.create_embed(db)?;
    let payload = MessagePayload::new().add_embed(embed).build();
    let _ = message.send(&state.rest, &payload).await;

    Ok(())
}
