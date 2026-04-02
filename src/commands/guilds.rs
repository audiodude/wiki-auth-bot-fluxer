use std::num::NonZeroU64;
use std::sync::Arc;

use fluxer_builders::MessagePayload;
use fluxer_core::structures::Message;
use wikiauthbot_common::i18n::LanguageId;
use wikiauthbot_db::{RoleRule, ServerSettingsData};

use crate::{BotState, Result};

async fn reply(state: &Arc<BotState>, message: &Message, text: &str) {
    let payload = MessagePayload::new().content(text).build();
    let _ = message.send(&state.rest, &payload).await;
}

pub async fn setup_server(
    state: &Arc<BotState>,
    message: &Message,
    args: &str,
    author_id: u64,
) -> Result {
    if !super::is_bot_owner(state.config, author_id) {
        reply(state, message, "Must be a bot owner to use this command.").await;
        return Ok(());
    }

    // Expected: guild_id welcome_channel auth_log deauth_log auth_role language allow_banned whois_ephemeral allow_partial
    let parts: Vec<&str> = args.split_whitespace().collect();
    if parts.len() != 9 {
        reply(
            state,
            message,
            "Usage: `wab!setup_server <guild_id> <welcome_channel> <auth_log> <deauth_log> <auth_role> <language> <allow_banned> <whois_ephemeral> <allow_partial>`",
        )
        .await;
        return Ok(());
    }

    let guild_id: u64 = parts[0].parse().unwrap_or(0);
    let welcome_channel_id: u64 = parts[1].parse().unwrap_or(0);
    let auth_log_channel_id: u64 = parts[2].parse().unwrap_or(0);
    let deauth_log_channel_id: u64 = parts[3].parse().unwrap_or(0);
    let authenticated_role_id: u64 = parts[4].parse().unwrap_or(0);
    let server_language = parts[5];
    let allow_banned_users: bool = parts[6].parse().unwrap_or(true);
    let whois_is_ephemeral: bool = parts[7].parse().unwrap_or(false);
    let allow_partially_blocked_users: bool = parts[8].parse().unwrap_or(true);

    if guild_id == 0 {
        reply(state, message, "Invalid guild ID.").await;
        return Ok(());
    }

    let Some(server_language) = LanguageId::try_from_str(server_language) else {
        reply(state, message, "Invalid server language.").await;
        return Ok(());
    };

    let data = ServerSettingsData {
        welcome_channel_id,
        auth_log_channel_id,
        deauth_log_channel_id,
        authenticated_role_id,
        server_language,
        allow_banned_users,
        whois_is_ephemeral,
        allow_partially_blocked_users,
    };

    let mut db = state.db.in_guild(NonZeroU64::new(guild_id).unwrap());

    if db.has_server_settings() {
        reply(state, message, "Server already set up.").await;
        return Ok(());
    }

    db.set_server_settings(data).await?;
    reply(state, message, "Server has been set up!").await;

    Ok(())
}

pub async fn fetch_server_settings(
    state: &Arc<BotState>,
    message: &Message,
    args: &str,
    author_id: u64,
) -> Result {
    if !super::is_bot_owner(state.config, author_id) {
        reply(state, message, "Must be a bot owner to use this command.").await;
        return Ok(());
    }

    let guild_id: u64 = args.trim().parse().unwrap_or(0);
    if guild_id == 0 {
        reply(state, message, "Usage: `wab!fetch_server_settings <guild_id>`").await;
        return Ok(());
    }

    let db = state.db.in_guild(NonZeroU64::new(guild_id).unwrap());
    if !db.has_server_settings() {
        reply(state, message, "Unknown server.").await;
        return Ok(());
    }
    let Some(data) = db.load_server_settings_weirdly() else {
        reply(state, message, "Could not load settings.").await;
        return Ok(());
    };

    let ServerSettingsData {
        welcome_channel_id,
        auth_log_channel_id,
        deauth_log_channel_id,
        authenticated_role_id,
        server_language,
        allow_banned_users,
        whois_is_ephemeral,
        allow_partially_blocked_users,
    } = data;
    let server_language = server_language.name();

    let text = format!(
        "```rust\n{data:#?}\n```\n\n\
         command to update settings:\n\
         ```\nwab!update_server_settings {guild_id} {welcome_channel_id} {auth_log_channel_id} {deauth_log_channel_id} \
         {authenticated_role_id} {server_language} {allow_banned_users} {whois_is_ephemeral} \
         {allow_partially_blocked_users}\n```"
    );
    reply(state, message, &text).await;
    Ok(())
}

pub async fn update_server_settings(
    state: &Arc<BotState>,
    message: &Message,
    args: &str,
    author_id: u64,
) -> Result {
    if !super::is_bot_owner(state.config, author_id) {
        reply(state, message, "Must be a bot owner to use this command.").await;
        return Ok(());
    }

    let parts: Vec<&str> = args.split_whitespace().collect();
    if parts.len() != 9 {
        reply(
            state,
            message,
            "Usage: `wab!update_server_settings <guild_id> <welcome_channel> <auth_log> <deauth_log> <auth_role> <language> <allow_banned> <whois_ephemeral> <allow_partial>`",
        )
        .await;
        return Ok(());
    }

    let guild_id: u64 = parts[0].parse().unwrap_or(0);
    let welcome_channel_id: u64 = parts[1].parse().unwrap_or(0);
    let auth_log_channel_id: u64 = parts[2].parse().unwrap_or(0);
    let deauth_log_channel_id: u64 = parts[3].parse().unwrap_or(0);
    let authenticated_role_id: u64 = parts[4].parse().unwrap_or(0);
    let server_language_str = parts[5];
    let allow_banned_users: bool = parts[6].parse().unwrap_or(true);
    let whois_is_ephemeral: bool = parts[7].parse().unwrap_or(false);
    let allow_partially_blocked_users: bool = parts[8].parse().unwrap_or(true);

    let Some(server_language) = LanguageId::try_from_str(server_language_str) else {
        reply(state, message, "Invalid server language.").await;
        return Ok(());
    };

    let mut db = state.db.in_guild(NonZeroU64::new(guild_id).unwrap());
    if !db.has_server_settings() {
        reply(state, message, "Unknown server.").await;
        return Ok(());
    }

    let data = ServerSettingsData {
        welcome_channel_id,
        auth_log_channel_id,
        deauth_log_channel_id,
        authenticated_role_id,
        server_language,
        allow_banned_users,
        whois_is_ephemeral,
        allow_partially_blocked_users,
    };

    db.update_server_settings(|_| data).await?;
    reply(state, message, "Done!").await;
    Ok(())
}

pub async fn set_server_language(
    state: &Arc<BotState>,
    message: &Message,
    args: &str,
    author_id: u64,
) -> Result {
    if !super::is_bot_owner(state.config, author_id) {
        reply(state, message, "Must be a bot owner to use this command.").await;
        return Ok(());
    }

    let parts: Vec<&str> = args.split_whitespace().collect();
    if parts.len() != 2 {
        reply(
            state,
            message,
            "Usage: `wab!set_server_language <guild_id> <language>`",
        )
        .await;
        return Ok(());
    }

    let guild_id: u64 = parts[0].parse().unwrap_or(0);
    let Some(server_language) = LanguageId::try_from_str(parts[1]) else {
        reply(state, message, "Invalid server language.").await;
        return Ok(());
    };

    let mut db = state.db.in_guild(NonZeroU64::new(guild_id).unwrap());
    let mut data = match db.load_server_settings_weirdly() {
        Some(d) => d,
        None => {
            reply(state, message, "Unknown server.").await;
            return Ok(());
        }
    };

    data.server_language = server_language;
    db.update_server_settings(|_| data).await?;
    reply(state, message, "Done!").await;
    Ok(())
}

pub async fn add_role_rule(
    state: &Arc<BotState>,
    message: &Message,
    args: &str,
    author_id: u64,
) -> Result {
    if !super::is_bot_owner(state.config, author_id) {
        reply(state, message, "Must be a bot owner to use this command.").await;
        return Ok(());
    }

    let parts: Vec<&str> = args.split_whitespace().collect();
    if parts.len() != 5 {
        reply(
            state,
            message,
            "Usage: `wab!add_role_rule <guild_id> <wiki> <group_name> <implicit_api_url> <role_id>`",
        )
        .await;
        return Ok(());
    }

    let guild_id: u64 = parts[0].parse().unwrap_or(0);
    let wiki = parts[1].to_string();
    let group_name = parts[2].to_string();
    let implicit_api_url = parts[3].to_string();
    let role_id: u64 = parts[4].parse().unwrap_or(0);

    let Some(role_id) = NonZeroU64::new(role_id) else {
        reply(state, message, "Role ID must be non-zero.").await;
        return Ok(());
    };

    let mut db = state.db.in_guild(NonZeroU64::new(guild_id).unwrap());
    db.add_role_rule(RoleRule {
        wiki,
        group_name,
        implicit_api_url,
        role_id,
    })
    .await?;
    reply(state, message, "Done!").await;
    Ok(())
}

pub async fn remove_role_rule(
    state: &Arc<BotState>,
    message: &Message,
    args: &str,
    author_id: u64,
) -> Result {
    if !super::is_bot_owner(state.config, author_id) {
        reply(state, message, "Must be a bot owner to use this command.").await;
        return Ok(());
    }

    let parts: Vec<&str> = args.split_whitespace().collect();
    if parts.len() != 2 {
        reply(
            state,
            message,
            "Usage: `wab!remove_role_rule <guild_id> <role_id>`",
        )
        .await;
        return Ok(());
    }

    let guild_id: u64 = parts[0].parse().unwrap_or(0);
    let role_id: u64 = parts[1].parse().unwrap_or(0);

    let mut db = state.db.in_guild(NonZeroU64::new(guild_id).unwrap());
    let count = db.remove_role_rule(role_id).await?;
    reply(state, message, &format!("Done! (affected {count} rows)")).await;
    Ok(())
}

pub async fn cleanup_roles(
    state: &Arc<BotState>,
    message: &Message,
    author_id: u64,
    guild_id: u64,
) -> Result {
    if !super::is_bot_owner(state.config, author_id) {
        reply(state, message, "Must be a bot owner or server admin to use this command.").await;
        return Ok(());
    }

    let db = state.db.in_guild(NonZeroU64::new(guild_id).unwrap());
    if !db.has_server_settings() {
        reply(state, message, "This server was not set up.").await;
        return Ok(());
    }

    // Note: Fluxer may not have a members_iter equivalent.
    // This would need to use the REST API to list members with pagination.
    reply(
        state,
        message,
        "Cleanup roles is not yet fully supported on Fluxer (requires member list pagination).",
    )
    .await;
    Ok(())
}

pub async fn debug_deauth(
    state: &Arc<BotState>,
    message: &Message,
    args: &str,
    author_id: u64,
) -> Result {
    if !super::is_bot_owner(state.config, author_id) {
        return Ok(());
    }

    let parts: Vec<&str> = args.split_whitespace().collect();
    if parts.is_empty() {
        reply(
            state,
            message,
            "Usage: `wab!debug_deauth <user_id> [guild_id]`",
        )
        .await;
        return Ok(());
    }

    let user_id: u64 = parts[0].parse().unwrap_or(0);

    if parts.len() >= 2 {
        let guild_id: u64 = parts[1].parse().unwrap_or(0);
        let successful = state
            .db
            .in_guild(NonZeroU64::new(guild_id).unwrap())
            .partial_deauth(user_id)
            .await?;
        reply(
            state,
            message,
            if successful { "Done." } else { "Not done." },
        )
        .await;
    } else {
        let (servers, entries) = state.db.full_deauth(user_id).await?;
        reply(
            state,
            message,
            &format!("found {entries} user authed to {servers} servers, now deleted."),
        )
        .await;
    }

    Ok(())
}
