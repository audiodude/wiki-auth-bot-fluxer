//! Helper functions wrapping fluxer-rest's generic HTTP client
//! with the Fluxer/Discord-compatible API routes.

use fluxer_builders::MessagePayloadData;
use fluxer_rest::{Rest, RestError};
use fluxer_types::routes::Routes;
use fluxer_types::user::ApiGuildMember;

pub async fn create_message(
    rest: &Rest,
    channel_id: &str,
    payload: &MessagePayloadData,
) -> Result<(), RestError> {
    let route = Routes::channel_messages(channel_id);
    let _: serde_json::Value = rest.post(&route, Some(payload)).await?;
    Ok(())
}

pub async fn add_member_role(
    rest: &Rest,
    guild_id: &str,
    user_id: &str,
    role_id: &str,
) -> Result<(), RestError> {
    let route = Routes::guild_member_role(guild_id, user_id, role_id);
    rest.put_empty(&route).await?;
    Ok(())
}

pub async fn remove_member_role(
    rest: &Rest,
    guild_id: &str,
    user_id: &str,
    role_id: &str,
) -> Result<(), RestError> {
    let route = Routes::guild_member_role(guild_id, user_id, role_id);
    rest.delete_route(&route).await?;
    Ok(())
}

pub async fn get_member(
    rest: &Rest,
    guild_id: &str,
    user_id: &str,
) -> Result<ApiGuildMember, RestError> {
    let route = Routes::guild_member(guild_id, user_id);
    rest.get(&route).await
}
