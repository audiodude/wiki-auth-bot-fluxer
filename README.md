# wikiauthbot-fluxer

A [Fluxer](https://fluxer.app) port of [wikiauthbot-ng](https://github.com/fee1-dead/wikiauthbot-ng/), the authentication bot for Wikimedia communities. Links Fluxer accounts to Wikimedia accounts via OAuth2, manages roles based on wiki group membership, and provides whois/reverse-whois lookups.

## Prerequisites

- **Rust** 1.80+
- **MySQL** (for persistent user/guild data)
- **Redis** (for auth session state and IPC between bot and OAuth server)
- A **Fluxer bot application** (see setup below)
- A **Wikimedia OAuth 2.0 consumer** (see setup below)
- A server with a public HTTPS endpoint (for the OAuth callback)

## Architecture

```
                                    +-----------------+
  User runs wab!auth  ──────────>  |  wikiauthbot-   |
  Bot sends OAuth link             |  fluxer (bot)   | <──── Fluxer Gateway (WebSocket)
                                   |  src/main.rs    |
                                   +-------+---------+
                                           |
                                     Redis queue
                                     (successful_auths)
                                           |
  User authenticates  ──────────>  +-------+---------+
  on Wikimedia OAuth               |  wikiauthbot-   |
  Callback hits /authorize         |  server         | <──── HTTPS (port 8000)
                                   +-------+---------+
                                           |
                                       MySQL DB
                                   (users, auths, guilds)
```

The bot and server communicate through a Redis queue. When a user completes OAuth on Wikimedia, the server pushes a `SuccessfulAuth` to Redis. The bot's background task picks it up, assigns roles, and notifies the user.

## Setup

_Important Note: Unlike the original WikiAuthBot 2, users of this bot are expected to obtain their own OAuth credentials (explained below) and host the bot themselves._

### 1. Register a Wikimedia OAuth consumer

Go to [Special:OAuthConsumerRegistration](https://meta.wikimedia.org/wiki/Special:OAuthConsumerRegistration) and create an OAuth 2.0 consumer:

- **Callback URL:** `https://your-domain.example/authorize`
- **Grants:** Basic rights (to read the user's identity)

After approval you'll receive a **consumer key** and **client secret**.

### 2. Create a Fluxer bot application

1. Open **User Settings** (gear icon) in Fluxer
2. Go to **Applications**, create a new application
3. Click **Regenerate** to get a bot token
4. Check the **"bot"** permission checkbox
5. Copy the **Authorize URL** and open it in your browser to invite the bot to your community

### 3. Configure

Create two config files:

**`/data/project/wikiauthbot-ng/config.toml`**

```toml
bot_owners = [ 123456789 ]  # Your Fluxer user ID(s)
oauth_consumer_key = "your-wikimedia-consumer-key"
```

**`/data/project/wikiauthbot-ng/config_secret.toml`**

```toml
discord_bot_token = "your-fluxer-bot-token"
oauth_client_secret = "your-wikimedia-client-secret"
redis_password = "your-redis-password"
sql_url = "mysql://user:password@localhost/wikiauthbot"
# Optional: webhook URL for operational logging
# discord_webhook_url = "https://api.fluxer.app/webhooks/..."
```

> To change these paths, edit `wikiauthbot-common/src/config.rs`.

### 4. Build

```bash
cargo build --release
```

This produces two binaries:

- `target/release/wikiauthbot-fluxer` (the bot)
- `target/release/wikiauthbot-server` (the OAuth callback server)

### 5. Run

```bash
# Both processes need to be running:
./target/release/wikiauthbot-fluxer &
./target/release/wikiauthbot-server &
```

The server listens on `0.0.0.0:8000`. Put a reverse proxy (nginx, caddy, etc.) in front of it with TLS so your OAuth callback URL works over HTTPS.

MySQL migrations run automatically on first startup.

### 6. Set up your community

Message the bot:

```
wab!setup_server <guild_id> <welcome_channel_id> <auth_log_channel_id> <deauth_log_channel_id> <authenticated_role_id> <language> <allow_banned> <whois_ephemeral> <allow_partially_blocked>
```

Create the channels and role in your Fluxer community first, then use their IDs. Example:

```
wab!setup_server 1234 5678 5679 5680 9999 en true false true
```

**Parameter reference:**

| Parameter                 | Description                                                |
| ------------------------- | ---------------------------------------------------------- |
| `guild_id`                | Your community's ID                                        |
| `welcome_channel_id`      | Channel for welcome messages (0 to disable)                |
| `auth_log_channel_id`     | Channel for auth log entries (0 to disable)                |
| `deauth_log_channel_id`   | Channel for deauth log entries (0 to disable)              |
| `authenticated_role_id`   | Role granted to authenticated users                        |
| `language`                | Language code (see `resources/` for options)               |
| `allow_banned`            | `true`/`false` -- allow blocked Wikimedia users to auth    |
| `whois_ephemeral`         | `true`/`false` -- unused on Fluxer (no ephemeral messages) |
| `allow_partially_blocked` | `true`/`false` -- allow partially blocked users            |

## Commands

### User commands (guild only)

| Command                   | Description                                              |
| ------------------------- | -------------------------------------------------------- |
| `wab!auth`                | Authenticate your Wikimedia account                      |
| `wab!deauth`              | Remove your authentication from this server              |
| `wab!whois [@user]`       | Look up Wikimedia info for a user (defaults to yourself) |
| `wab!revwhois <username>` | Find Fluxer accounts linked to a Wikimedia username      |

### Admin commands (bot owner only)

| Command                                                           | Description                                |
| ----------------------------------------------------------------- | ------------------------------------------ |
| `wab!setup_server ...`                                            | Initial server configuration               |
| `wab!update_server_settings ...`                                  | Update existing server settings            |
| `wab!fetch_server_settings <guild_id>`                            | View current settings                      |
| `wab!set_server_language <guild_id> <lang>`                       | Change server language                     |
| `wab!add_role_rule <guild_id> <wiki> <group> <api_url> <role_id>` | Add a role rule                            |
| `wab!remove_role_rule <guild_id> <role_id>`                       | Remove a role rule                         |
| `wab!cleanup_roles`                                               | Remove auth role from unrecognized members |
| `wab!debug_deauth <user_id> [guild_id]`                           | Manually deauth a user                     |

## Role rules

Role rules automatically assign roles based on Wikimedia group membership. Examples:

```
# Give role 1111 to anyone in the "sysop" group on enwiki
wab!add_role_rule 1234 enwiki sysop "" 1111

# Give role 2222 to anyone with the global "steward" group
wab!add_role_rule 1234 * steward "" 2222

# Give role 3333 to "interface-admin" on zhwiki (requires separate API query)
wab!add_role_rule 1234 zhwiki interface-admin https://zh.wikipedia.org 3333
```

## Localization

Supported languages: az, be, bg, bn, bs, da, de, en, es, fr, it, ja, lo, ms, pl, ru, tok, uk, vi, zh-hans.

Translation files are in `resources/*.ftl` using [Fluent](https://projectfluent.org/) syntax.

## Differences from wikiauthbot-ng (Discord version)

- **Prefix commands only** (`wab!`) -- Fluxer does not yet support slash commands/interactions
- **No button prompts** -- confirmations use text replies; existing-user re-auth auto-proceeds
- **No ephemeral messages** -- all bot responses are visible in the channel
- **`cleanup_roles` is limited** -- requires Fluxer member list pagination (not yet implemented)
- Uses `fluxer-core` 0.3.1 instead of serenity/poise

## License

Same license as wikiauthbot-ng.
