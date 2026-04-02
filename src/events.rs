use std::num::NonZeroU64;
use std::sync::Arc;

use fluxer_builders::MessagePayload;
use fluxer_core::client::typed_events::DispatchEvent;
use fred::error::{Error as RedisError, ErrorKind as RedisErrorKind};
use tokio::spawn;
use tracing::trace;
use wikiauthbot_common::webhook_println;

use crate::commands;
use crate::commands::whois::{check_blocks, fetch_whois, update_roles};
use crate::fluxer_api;
use crate::{BotState, Result};

pub async fn init(state: &Arc<BotState>) -> color_eyre::Result<()> {
    let mwclient = state.mwclient.clone();
    let parent_db = state.db.clone();
    let db = parent_db.get_child().await?;
    let rest = state.rest.clone();

    spawn(async move {
        loop {
            let succ = match db.recv_successful_req().await {
                Ok(x) => x,
                Err(e) => {
                    if let Some(re) = e.downcast_ref::<RedisError>() {
                        if let RedisErrorKind::Timeout = re.kind() {
                            continue;
                        }
                    }
                    webhook_println!("couldn't receive successful request! {e}");
                    tracing::error!(?e, "couldn't receive successful request");
                    continue;
                }
            };

            commands::auth::handle_successful_auth(succ, &rest, &parent_db, &mwclient).await;
        }
    });
    Ok(())
}

pub async fn handle_event(event: DispatchEvent, state: &Arc<BotState>) -> Result {
    match event {
        DispatchEvent::Ready => {
            eprintln!("fluxer bot is ready");
            webhook_println!("Ready");
            init(state).await?;
        }
        DispatchEvent::MessageCreate { message, .. } => {
            let content = message.content.trim();
            if content.starts_with("wab!") {
                if let Err(e) = commands::dispatch(state, &message).await {
                    tracing::error!(?e, "error in command");
                    webhook_println!("error in command: {e}");
                    let payload = MessagePayload::new()
                        .content("An error occurred while processing your command.")
                        .build();
                    let _ = message.send(&state.rest, &payload).await;
                }
            }
        }
        DispatchEvent::GuildMemberAdd { member } => {
            let guild_id = &member.guild_id;
            let guild_id_u64: u64 = guild_id.parse().unwrap_or(0);
            if guild_id_u64 == 0 {
                return Ok(());
            }
            let db = state.db.in_guild(NonZeroU64::new(guild_id_u64).unwrap());
            trace!(?guild_id, "new member");

            if let Some(chan) = db.welcome_channel_id() {
                let user_id = &member.user.id;
                let mention = format!("<@{user_id}>");

                let discord_id: u64 = user_id.parse().unwrap_or(0);
                let content = if let Ok(Some(whois)) = db.whois(discord_id).await {
                    if let Some(authenticated_role) = db.authenticated_role_id() {
                        let _ = fluxer_api::add_member_role(
                            &state.rest,
                            guild_id,
                            user_id,
                            &authenticated_role.get().to_string(),
                        )
                        .await;
                    }
                    match fetch_whois(&state.mwclient, whois.wikimedia_id).await {
                        Ok(whois) => {
                            let whois = whois.into_embeddable(discord_id).await?;
                            if check_blocks(&state.rest, &db, discord_id, &whois)
                                .await?
                                .is_continue()
                            {
                                update_roles(&state.rest, &db, discord_id, &whois).await?;
                            }
                            let name = whois.name;
                            let user_link = db.user_link(&name)?;
                            wikiauthbot_db::msg!(
                                db,
                                "welcome_has_auth",
                                mention = mention,
                                name = name,
                                user_link = user_link
                            )?
                        }
                        _ => {
                            tracing::error!("failed to fetch whois!");
                            wikiauthbot_db::msg!(
                                db,
                                "welcome_has_auth_failed",
                                mention = mention
                            )?
                        }
                    }
                } else {
                    wikiauthbot_db::msg!(db, "welcome", mention = mention)?
                };

                let payload = MessagePayload::new().content(&*content).build();
                let _ =
                    fluxer_api::create_message(&state.rest, &chan.get().to_string(), &payload)
                        .await;
            }
        }
        _ => {}
    }
    Ok(())
}
