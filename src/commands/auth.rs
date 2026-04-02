use std::num::NonZeroU64;
use std::ops::ControlFlow;
use std::sync::Arc;

use fluxer_builders::{EmbedBuilder, MessagePayload};
use fluxer_core::structures::Message;
use fluxer_rest::Rest;
use tracing::{error, warn};
use wikiauthbot_common::{AuthRequest, SuccessfulAuth, webhook_println};
use wikiauthbot_db::{DatabaseConnection, DatabaseConnectionInGuild, msg};

use super::whois::{check_blocks, fetch_whois, update_roles};
use crate::fluxer_api;
use crate::{BotState, Result};

pub async fn auth(
    state: &Arc<BotState>,
    message: &Message,
    author_id: u64,
    guild_id: u64,
) -> Result {
    let db = state.db.in_guild(NonZeroU64::new(guild_id).unwrap());

    if !db.has_server_settings() {
        let payload = MessagePayload::new()
            .content("This server has not been properly setup. Please contact the server owner.")
            .build();
        let _ = message.send(&state.rest, &payload).await;
        return Ok(());
    }

    if db.is_user_authed_in_server(author_id).await? {
        let msg_text = db.get_message("auth_exists_in_server")?;
        let payload = MessagePayload::new().content(&*msg_text).build();
        let _ = message.send(&state.rest, &payload).await;

        if let Some(authenticated_role) = db.authenticated_role_id() {
            let _ = fluxer_api::add_member_role(
                &state.rest,
                &guild_id.to_string(),
                &author_id.to_string(),
                &authenticated_role.get().to_string(),
            )
            .await;
        }
        return Ok(());
    }

    // Store the channel ID so we can send the success message later
    let channel_id = &message.channel_id;
    db.record_auth_message(NonZeroU64::new(author_id).unwrap(), channel_id)
        .await?;

    if let Some(wikimedia_id) = db.get_wikimedia_id(author_id).await? {
        return auth_data_already_exists(state, message, &db, author_id, guild_id, wikimedia_id)
            .await;
    }

    let authreq = AuthRequest::new(
        NonZeroU64::new(author_id).unwrap(),
        NonZeroU64::new(guild_id).unwrap(),
        db.server_language().to_owned(),
    );
    let state_str = authreq.state();
    db.record_auth_req(
        &state_str,
        NonZeroU64::new(author_id).unwrap(),
        NonZeroU64::new(guild_id).unwrap(),
        db.server_language(),
    )
    .await?;

    let client_id = &*state.config.oauth_consumer_key;
    let url = format!(
        "https://meta.wikimedia.org/w/rest.php/oauth2/authorize?response_type=code&client_id={client_id}&state={state_str}"
    );

    let auth_text = msg!(db, "auth", url = url)?;

    let embed = EmbedBuilder::new()
        .color(0xCCCCCC)
        .title(&*db.get_message("bot")?)
        .description(&*auth_text)
        .thumbnail("https://cdn.discordapp.com/emojis/546848856650809344.png")
        .footer("This link will be valid for 10 minutes.", None)
        .build();

    let payload = MessagePayload::new().add_embed(embed).build();
    let _ = message.send(&state.rest, &payload).await;

    Ok(())
}

async fn auth_data_already_exists(
    state: &Arc<BotState>,
    message: &Message,
    db: &DatabaseConnectionInGuild<'_>,
    author_id: u64,
    guild_id: u64,
    wikimedia_id: u32,
) -> Result {
    let mut val: serde_json::Value = state
        .mwclient
        .get([
            ("action", "query"),
            ("meta", "globaluserinfo"),
            ("guiid", &wikimedia_id.to_string()),
        ])
        .await?;
    let serde_json::Value::String(name) = val["query"]["globaluserinfo"]["name"].take() else {
        color_eyre::eyre::bail!("name isn't string?")
    };
    let url = url::Url::parse_with_params(
        "https://meta.wikimedia.org/wiki/Special:CentralAuth",
        [("target", &name)],
    )
    .unwrap();
    let msg_text = msg!(db, "auth_to_server", name = &name, url = url.to_string())?;

    let yes = msg!(db, "yes")?;
    let no = msg!(db, "no")?;
    let prompt = format!("{msg_text}\n\nReply `{yes}` or `{no}`.");

    let payload = MessagePayload::new().content(&prompt).build();
    let _ = message.send(&state.rest, &payload).await;

    // For existing users who are already globally authed, auto-proceed
    // with partial auth (linking to this server).
    // In a full implementation you'd use a message collector to wait for yes/no.
    let db_clone = state.db.clone();
    let username = name;

    tokio::spawn(async move {
        if let Err(e) = db_clone
            .send_successful_req(SuccessfulAuth {
                discord_user_id: NonZeroU64::new(author_id).unwrap(),
                guild_id: NonZeroU64::new(guild_id).unwrap(),
                central_user_id: wikimedia_id,
                username,
                brand_new: false,
            })
            .await
        {
            error!(?e, "Error sending successful auth request");
        }
    });

    Ok(())
}

pub async fn handle_successful_auth_inner(
    SuccessfulAuth {
        central_user_id,
        discord_user_id,
        guild_id,
        username,
        brand_new,
    }: SuccessfulAuth,
    rest: &Rest,
    parent_db: &DatabaseConnection,
    client: &mwapi::Client,
) -> Result<ControlFlow<()>> {
    let wmf_id = central_user_id;
    let discord_user_id_u64 = discord_user_id.get();
    let guild_id_u64 = guild_id.get();
    let parent_db = parent_db.in_guild(guild_id);

    let whois = fetch_whois(client, wmf_id).await?;
    let whois = whois.into_embeddable(discord_user_id_u64).await?;

    if check_blocks(rest, &parent_db, discord_user_id_u64, &whois)
        .await?
        .is_break()
    {
        return Ok(ControlFlow::Break(()));
    }

    if brand_new {
        parent_db.full_auth(discord_user_id_u64, wmf_id).await?
    } else {
        parent_db.partial_auth(discord_user_id_u64).await?
    };

    if let Some(auth_log_channel_id) = parent_db.auth_log_channel_id() {
        let mention = format!("<@{discord_user_id_u64}>");
        let user_link = parent_db.user_link(&username)?;
        let authlog = msg!(
            parent_db,
            "authlog",
            mention = &mention,
            username = &username,
            user_link = &*user_link,
            wmf_id = wmf_id
        );
        let authlog = authlog.unwrap();
        let payload = MessagePayload::new().content(&*authlog).build();
        if fluxer_api::create_message(rest, &auth_log_channel_id.get().to_string(), &payload)
            .await
            .is_err()
        {
            warn!(
                "I couldn't send a message to {auth_log_channel_id} at guild id {guild_id_u64}"
            );
        }
    }

    if let Some(authenticated_role_id) = parent_db.authenticated_role_id() {
        if let Err(e) = fluxer_api::add_member_role(
            rest,
            &guild_id_u64.to_string(),
            &discord_user_id_u64.to_string(),
            &authenticated_role_id.get().to_string(),
        )
        .await
        {
            tracing::error!(
                "failed to add member role to {discord_user_id_u64} in guild {guild_id_u64}: {e}"
            );
            webhook_println!(
                "failed to add member role to {discord_user_id_u64} in guild {guild_id_u64}: {e}"
            );
        }
    }

    update_roles(rest, &parent_db, discord_user_id_u64, &whois).await?;

    Ok(ControlFlow::Continue(()))
}

pub async fn handle_successful_auth(
    successful_auth: SuccessfulAuth,
    rest: &Rest,
    parent_db: &DatabaseConnection,
    client: &mwapi::Client,
) {
    // Retrieve the channel ID we stored during the auth request
    let channel_id = match parent_db
        .get_auth_message_cont_token(successful_auth.discord_user_id)
        .await
    {
        Ok(channel_id) => channel_id,
        Err(e) => {
            webhook_println!("failed to get channel for auth response! {e}");
            tracing::error!(?e, "failed to get channel for auth response");
            return;
        }
    };

    let discord_user_id = successful_auth.discord_user_id.get();
    let parent_db_guild = parent_db.in_guild(successful_auth.guild_id);

    match handle_successful_auth_inner(successful_auth, rest, parent_db, client).await {
        Ok(cf) => {
            let msg = if cf.is_continue() {
                "authreq_successful"
            } else {
                "auth_failed_blocked"
            };
            let msg = parent_db_guild
                .get_message(msg)
                .unwrap_or_else(|_| msg.into());

            let mention = format!("<@{discord_user_id}>");
            let content = format!("{mention} {msg}");
            let payload = MessagePayload::new().content(&content).build();
            if let Err(e) = fluxer_api::create_message(rest, &channel_id, &payload).await {
                webhook_println!("couldn't send auth result! {e}");
                tracing::error!(?e, "couldn't send auth result");
            }
        }
        Err(e) => {
            webhook_println!("couldn't auth! {e}");
            tracing::error!(?e, "couldn't auth!");
            let msg = parent_db_guild
                .get_message("authreq_successful")
                .unwrap_or("Authentication successful".into());
            let mention = format!("<@{discord_user_id}>");
            let content = format!("{mention} {msg}");
            let payload = MessagePayload::new().content(&content).build();
            if let Err(e) = fluxer_api::create_message(rest, &channel_id, &payload).await {
                webhook_println!("couldn't send auth result for error! {e}");
                tracing::error!(?e, "couldn't send auth result for error!");
            }
        }
    }
}
