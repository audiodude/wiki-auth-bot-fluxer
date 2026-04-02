use std::sync::Arc;

use fluxer_core::client::{Client, ClientOptions};
use fluxer_rest::Rest;
use tracing::info;
use wikiauthbot_common::{Config, webhook_println};
use wikiauthbot_db::DatabaseConnection;

mod commands;
mod events;
pub mod fluxer_api;

pub struct BotState {
    pub rest: Rest,
    pub mwclient: mwapi::Client,
    pub db: DatabaseConnection,
    pub config: &'static Config,
}

type Error = color_eyre::Report;
type Result<T = (), E = Error> = std::result::Result<T, E>;

fn main() -> Result<()> {
    wikiauthbot_common::setup_common()?;
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(main_inner())
}

async fn bot_start() -> Result<()> {
    let config = Config::get()?;
    let db = DatabaseConnection::prod().await?;
    let mwclient = wikiauthbot_common::mwclient().await?;

    info!("data setup complete");

    // Fluxer gateway intents:
    // GUILDS (1<<0) | GUILD_MEMBERS (1<<1) | GUILD_MESSAGES (1<<9) | MESSAGE_CONTENT (1<<15)
    let intents = (1 << 0) | (1 << 1) | (1 << 9) | (1 << 15);

    let options = ClientOptions {
        intents,
        wait_for_guilds: true,
        ..Default::default()
    };

    let mut client = Client::new(options);
    let rest = client.rest.clone();

    let state = Arc::new(BotState {
        rest: rest.clone(),
        mwclient,
        db,
        config,
    });

    let state_clone = state.clone();
    client.on_typed(move |event| {
        let state = state_clone.clone();
        Box::pin(async move {
            if let Err(e) = events::handle_event(event, &state).await {
                tracing::error!(?e, "error handling event");
                webhook_println!("error handling event: {e}");
            }
        })
    });

    info!("logging in to fluxer...");
    if let Err(e) = client.login(&config.discord_bot_token).await {
        tracing::error!("login error: {e:?}");
        webhook_println!("login error: {e:?}");
    }

    Ok(())
}

async fn main_inner() -> Result<()> {
    webhook_println!("I'm very early in the starting process :3");
    tokio::spawn(bot_start());

    tokio::signal::ctrl_c().await?;

    Ok(())
}
