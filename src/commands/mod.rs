use std::sync::Arc;

use fluxer_core::structures::Message;

use crate::{BotState, Result};

pub mod auth;
mod deauth;
mod guilds;
mod revwhois;
pub mod whois;

/// Parse a command and its arguments from a message starting with "wab!"
fn parse_command(content: &str) -> Option<(&str, &str)> {
    let content = content.strip_prefix("wab!")?;
    let content = content.trim();
    if let Some((cmd, args)) = content.split_once(char::is_whitespace) {
        Some((cmd, args.trim()))
    } else {
        Some((content, ""))
    }
}

/// Check if the message author is a bot owner
fn is_bot_owner(config: &wikiauthbot_common::Config, user_id: u64) -> bool {
    config
        .bot_owners
        .iter()
        .any(|&owner| owner.get() == user_id)
}

/// Parse a user mention like <@123456> or a raw user ID
fn parse_user_id(s: &str) -> Option<u64> {
    let s = s.trim();
    if let Some(inner) = s.strip_prefix("<@").and_then(|s| s.strip_suffix('>')) {
        // strip optional ! for nickname mentions
        let inner = inner.strip_prefix('!').unwrap_or(inner);
        inner.parse().ok()
    } else {
        s.parse().ok()
    }
}

pub async fn dispatch(state: &Arc<BotState>, message: &Message) -> Result {
    let Some((cmd, args)) = parse_command(&message.content) else {
        return Ok(());
    };

    let author_id: u64 = message.author.id.parse().unwrap_or(0);
    let guild_id: Option<u64> = message
        .guild_id
        .as_ref()
        .and_then(|id| id.parse().ok());

    match cmd {
        // User commands (guild only)
        "auth" => {
            let Some(guild_id) = guild_id else {
                return Ok(());
            };
            auth::auth(state, message, author_id, guild_id).await?;
        }
        "deauth" => {
            let Some(guild_id) = guild_id else {
                return Ok(());
            };
            deauth::deauth(state, message, author_id, guild_id).await?;
        }
        "whois" => {
            let Some(guild_id) = guild_id else {
                return Ok(());
            };
            let target_id = if args.is_empty() {
                author_id
            } else {
                parse_user_id(args).unwrap_or(author_id)
            };
            whois::whois_cmd(state, message, target_id, guild_id).await?;
        }
        "revwhois" => {
            let Some(guild_id) = guild_id else {
                return Ok(());
            };
            if args.is_empty() {
                let payload = fluxer_builders::MessagePayload::new()
                    .content("Usage: `wab!revwhois <wikimedia username>`")
                    .build();
                let _ = message.send(&state.rest, &payload).await;
                return Ok(());
            }
            revwhois::revwhois(state, message, args, guild_id).await?;
        }

        // Admin/owner commands (DM or guild)
        "setup_server" => {
            guilds::setup_server(state, message, args, author_id).await?;
        }
        "update_server_settings" => {
            guilds::update_server_settings(state, message, args, author_id).await?;
        }
        "fetch_server_settings" => {
            guilds::fetch_server_settings(state, message, args, author_id).await?;
        }
        "set_server_language" => {
            guilds::set_server_language(state, message, args, author_id).await?;
        }
        "add_role_rule" => {
            guilds::add_role_rule(state, message, args, author_id).await?;
        }
        "remove_role_rule" => {
            guilds::remove_role_rule(state, message, args, author_id).await?;
        }
        "cleanup_roles" => {
            let Some(guild_id) = guild_id else {
                return Ok(());
            };
            guilds::cleanup_roles(state, message, author_id, guild_id).await?;
        }
        "debug_deauth" => {
            guilds::debug_deauth(state, message, args, author_id).await?;
        }
        _ => {
            // Unknown command, silently ignore
        }
    }
    Ok(())
}
