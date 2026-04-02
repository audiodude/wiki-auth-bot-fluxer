use std::num::NonZeroU64;
use std::sync::Arc;

use fluxer_builders::MessagePayload;
use fluxer_core::structures::Message;
use wikiauthbot_db::msg;

use crate::fluxer_api;
use crate::{BotState, Result};

pub async fn deauth(
    state: &Arc<BotState>,
    message: &Message,
    author_id: u64,
    guild_id: u64,
) -> Result {
    let db = state.db.in_guild(NonZeroU64::new(guild_id).unwrap());

    if db.whois(author_id).await?.is_none() {
        let msg_text = msg!(db, "deauth_not_found")?;
        let payload = MessagePayload::new().content(&*msg_text).build();
        let _ = message.send(&state.rest, &payload).await;
        return Ok(());
    }

    let num_guilds = db.count_guilds_authed_to(author_id).await?;
    assert_ne!(0, num_guilds);

    let guild_id_str = guild_id.to_string();
    let author_id_str = author_id.to_string();

    if num_guilds == 1 {
        // Single server deauth - remove roles, then remove from DB
        for role in db.all_managed_roles() {
            let _ = fluxer_api::remove_member_role(
                &state.rest,
                &guild_id_str,
                &author_id_str,
                &role.get().to_string(),
            )
            .await;
        }

        if let Some(chan) = db.deauth_log_channel_id() {
            let mention = format!("<@{author_id}>");
            let log_msg = msg!(db, "deauth_log", mention = mention)?;
            let payload = MessagePayload::new().content(&*log_msg).build();
            let _ =
                fluxer_api::create_message(&state.rest, &chan.get().to_string(), &payload).await;
        }

        state.db.full_deauth(author_id).await?;
        let done_msg = msg!(db, "deauth_done")?;
        let payload = MessagePayload::new().content(&*done_msg).build();
        let _ = message.send(&state.rest, &payload).await;
    } else {
        // Multi-server: for simplicity without buttons, deauth from current server only.
        let prompt = format!(
            "{}\n\nReply `all` to deauthenticate from all {} servers, or `here` for this server only.",
            msg!(db, "deauth_more", num_servers_authed = num_guilds)?,
            num_guilds
        );
        let payload = MessagePayload::new().content(&prompt).build();
        let _ = message.send(&state.rest, &payload).await;

        // Default to partial deauth from current server for safety.
        for role in db.all_managed_roles() {
            let _ = fluxer_api::remove_member_role(
                &state.rest,
                &guild_id_str,
                &author_id_str,
                &role.get().to_string(),
            )
            .await;
        }

        if let Some(chan) = db.deauth_log_channel_id() {
            let mention = format!("<@{author_id}>");
            let log_msg = msg!(db, "deauth_log", mention = mention)?;
            let payload = MessagePayload::new().content(&*log_msg).build();
            let _ =
                fluxer_api::create_message(&state.rest, &chan.get().to_string(), &payload).await;
        }

        db.partial_deauth(author_id).await?;
        let done_msg = msg!(db, "deauth_more_single_done")?;
        let payload = MessagePayload::new().content(&*done_msg).build();
        let _ = message.send(&state.rest, &payload).await;
    }

    Ok(())
}
