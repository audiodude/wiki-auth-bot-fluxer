use std::collections::HashSet;
use std::num::NonZeroU64;
use std::ops::ControlFlow;

use color_eyre::eyre::Context;
use fluxer_rest::Rest;
use tracing::warn;
use wikiauthbot_common::mwclient_with_url;
use wikiauthbot_db::DatabaseConnectionInGuild;

use super::fetch::EmbeddableWhois;
use crate::fluxer_api;
use crate::Result;

pub(crate) async fn check_blocks(
    rest: &Rest,
    db: &DatabaseConnectionInGuild<'_>,
    discord_user_id: u64,
    whois: &EmbeddableWhois,
) -> Result<ControlFlow<()>> {
    if db.disallows_block_status(whois.blocked) {
        if let Some(auth) = db.authenticated_role_id() {
            let _ = fluxer_api::remove_member_role(
                rest,
                &db.guild_id().get().to_string(),
                &discord_user_id.to_string(),
                &auth.get().to_string(),
            )
            .await;
        }
        Ok(ControlFlow::Break(()))
    } else {
        Ok(ControlFlow::Continue(()))
    }
}

pub(crate) async fn update_roles(
    rest: &Rest,
    db: &DatabaseConnectionInGuild<'_>,
    discord_user_id: u64,
    whois: &EmbeddableWhois,
) -> Result {
    let guild_id_str = db.guild_id().get().to_string();
    let user_id_str = discord_user_id.to_string();

    // Determine which managed roles the user currently has
    let roles_before: HashSet<NonZeroU64> =
        match fluxer_api::get_member(rest, &guild_id_str, &user_id_str).await {
            Ok(member) => {
                let member_roles: HashSet<u64> = member
                    .roles
                    .iter()
                    .filter_map(|r: &String| r.parse::<u64>().ok())
                    .collect();
                let managed_roles: HashSet<u64> = db
                    .authenticated_role_id()
                    .into_iter()
                    .chain(db.role_rules().iter().flatten().map(|rule| rule.role_id))
                    .map(|id| id.get())
                    .collect();
                member_roles
                    .intersection(&managed_roles)
                    .copied()
                    .filter_map(NonZeroU64::new)
                    .collect()
            }
            Err(_) => {
                warn!("I couldn't get member; this is not supposed to happen");
                return Ok(());
            }
        };

    let mut roles_after: HashSet<NonZeroU64> = HashSet::new();
    roles_after.extend(db.authenticated_role_id());

    if let Some(rules) = db.role_rules() {
        for rule in rules {
            if !rule.implicit_api_url.is_empty() {
                let url = format!("{}/w/api.php", rule.implicit_api_url);
                let v = mwclient_with_url(&url)
                    .await?
                    .get_value(&[
                        ("action", "query"),
                        ("list", "users"),
                        ("ususers", &whois.name),
                        ("usprop", "groups"),
                    ])
                    .await
                    .wrap_err("querying API")?["query"]["users"][0]["groups"]
                    .take();

                if v.is_null() {
                    continue;
                }

                let groups: Vec<String> = serde_json::from_value(v)?;

                if groups.contains(&rule.group_name) {
                    roles_after.insert(rule.role_id);
                }
            } else if (rule.wiki == "*" || rule.wiki == "global")
                && whois.groups.contains(&rule.group_name)
            {
                roles_after.insert(rule.role_id);
            } else {
                for wiki in &whois.wikis {
                    if wiki.wiki == rule.wiki && wiki.groups.contains(&rule.group_name) {
                        roles_after.insert(rule.role_id);
                    }
                }
            }
        }
    }

    for &role in roles_after.difference(&roles_before) {
        let _ = fluxer_api::add_member_role(
            rest,
            &guild_id_str,
            &user_id_str,
            &role.get().to_string(),
        )
        .await;
    }

    for role in roles_before.difference(&roles_after) {
        let _ = fluxer_api::remove_member_role(
            rest,
            &guild_id_str,
            &user_id_str,
            &role.get().to_string(),
        )
        .await;
    }

    Ok(())
}
