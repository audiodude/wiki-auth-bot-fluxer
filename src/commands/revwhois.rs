use std::sync::Arc;

use fluxer_builders::MessagePayload;
use fluxer_core::structures::Message;
use serde_json::Value;
use wikiauthbot_db::msg;

use crate::{BotState, Result};

pub async fn revwhois(
    state: &Arc<BotState>,
    message: &Message,
    user: &str,
    guild_id: u64,
) -> Result {
    let db = state.db.in_guild(std::num::NonZeroU64::new(guild_id).unwrap());
    let mut val: Value = match state
        .mwclient
        .get([
            ("action", "query"),
            ("meta", "globaluserinfo"),
            ("guiuser", user),
        ])
        .await
    {
        Ok(val) => val,
        Err(_) => {
            let msg_text = db.get_message("revwhois_fail")?;
            let payload = MessagePayload::new().content(&*msg_text).build();
            let _ = message.send(&state.rest, &payload).await;
            return Ok(());
        }
    };

    let Some(id) = val["query"]["globaluserinfo"]["id"].take().as_u64() else {
        let msg_text = db.get_message("revwhois_fail")?;
        let payload = MessagePayload::new().content(&*msg_text).build();
        let _ = message.send(&state.rest, &payload).await;
        return Ok(());
    };

    let results = db.revwhois(id as u32).await?;

    let user_link = db.user_link(user)?;
    let content = match &results[..] {
        [] => msg!(
            db,
            "revwhois_no_auth",
            name = user,
            user_link = user_link
        )?,
        &[id] => msg!(
            db,
            "revwhois_one",
            name = user,
            user_link = user_link,
            mention = format!("<@{id}>"),
        )?,
        ids => {
            let mentions = ids
                .iter()
                .copied()
                .map(|id| format!("\n* <@{id}>"))
                .collect::<String>();
            msg!(
                db,
                "revwhois_multiple",
                name = user,
                user_link = user_link,
                mentions = mentions,
            )?
        }
    };

    let payload = MessagePayload::new().content(&*content).build();
    let _ = message.send(&state.rest, &payload).await;
    Ok(())
}
